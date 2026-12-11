//! The app's view in Rune's headless runtime: no window, no web view, no server.

use std::path::PathBuf;

use rune::{Env, Ime, Key, KeyEvent, Mods, Runtime};
use rubric_app::state::State;

pub fn runtime_sized(text: &str, caret: usize, size: (f32, f32)) -> Runtime<State> {
    let mut s = State::open(PathBuf::from("/nonexistent/post.md"), text.to_string());
    s.edit.set_caret(caret);
    s.width = size.0;
    s.height = size.1;
    let mut rt = Runtime::with_text(s, rubric_app::view, size, Env::new(false, 1.0), rubric_app::fonts::text_system());
    rt.on_key = Some(rubric_app::editor::window_key);
    rt.frame(0.0);
    rt
}

pub fn runtime(text: &str, caret: usize) -> Runtime<State> {
    runtime_sized(text, caret, (1000.0, 700.0))
}

fn press(rt: &mut Runtime<State>, key: Key) {
    rt.key(KeyEvent { key, mods: Mods::default() });
    rt.frame(1.0 / 60.0);
}

fn editor_focused(rt: &Runtime<State>) -> bool {
    rt.elements().into_iter().any(|e| e.key.as_deref() == Some("editor") && e.focused)
}

fn field_focused(rt: &Runtime<State>) -> bool {
    rt.elements().into_iter().any(|e| e.key.as_deref() == Some("panel-field") && e.focused)
}

#[test]
fn a_typed_character_lands_in_the_text_and_the_version_goes_up() {
    let mut rt = runtime("# Hi\n\nbody", 10);
    assert!(editor_focused(&rt));
    rt.ime(Ime::Commit("x".into()));
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.edit.text, "# Hi\n\nbodyx");
    assert_eq!(rt.state.version, 2);
}

#[test]
fn return_makes_a_new_line_as_one_change() {
    let mut rt = runtime("ab", 1);
    press(&mut rt, Key::Enter);
    assert_eq!(rt.state.edit.text, "a\nb");
    assert_eq!(rt.state.version, 2);
}

#[test]
fn tab_leaves_the_text_and_the_focus_alone() {
    let mut rt = runtime("ab", 1);
    press(&mut rt, Key::Tab);
    assert_eq!(rt.state.edit.text, "ab");
    assert_eq!(rt.state.version, 1);
    assert!(editor_focused(&rt));
}

#[test]
fn a_space_after_an_opener_adds_the_closer_as_one_change() {
    let mut rt = runtime("a\n:::", 5);
    press(&mut rt, Key::Text(" ".into()));
    assert_eq!(rt.state.edit.text, "a\n::: \n:::");
    assert_eq!(rt.state.version, 2);
    assert_eq!(rt.state.edit.range(), (6, 6));
}

#[test]
fn dragging_the_divider_moves_the_split_by_the_distance_over_the_width() {
    let mut rt = runtime("text", 0);
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.width, 1000.0);
    let (x, y) = rt.find("divider").unwrap();
    rt.pointer_down(x, y);
    rt.frame(1.0 / 60.0);
    rt.pointer_move(x + 50.0, y);
    rt.frame(1.0 / 60.0);
    rt.pointer_move(x + 100.0, y);
    rt.frame(1.0 / 60.0);
    rt.pointer_up(x + 100.0, y);
    rt.frame(1.0 / 60.0);
    let room = 1000.0 - rubric_app::DIVIDER;
    assert!((rt.state.split - (0.5 + 100.0 / room)).abs() < 1e-4, "split {}", rt.state.split);
    // And dragged near the right edge, it snaps to writing only.
    let (x, y) = rt.find("divider").unwrap();
    rt.pointer_down(x, y);
    rt.frame(1.0 / 60.0);
    rt.pointer_move(x + 380.0, y);
    rt.frame(1.0 / 60.0);
    rt.pointer_up(x + 380.0, y);
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.split, 1.0);
    // To the left edge (page only) and back: the writing still takes typing.
    let (x, y) = rt.find("divider").unwrap();
    rt.pointer_down(x, y);
    rt.frame(1.0 / 60.0);
    rt.pointer_move(x - 990.0, y);
    rt.frame(1.0 / 60.0);
    rt.pointer_up(x - 990.0, y);
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.split, 0.0);
    let (x, y) = rt.find("divider").unwrap();
    rt.pointer_down(x, y);
    rt.frame(1.0 / 60.0);
    rt.pointer_move(x + 497.0, y);
    rt.frame(1.0 / 60.0);
    rt.pointer_up(x + 497.0, y);
    rt.frame(1.0 / 60.0);
    rt.ime(Ime::Commit("x".into()));
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.edit.text, "xtext");
}

#[test]
fn a_typed_character_sends_the_whole_text_with_the_next_version() {
    let mut rt = runtime("ab\ncd", 5);
    let (client, sent) = rubric_app::lsp::Client::recording();
    rubric_app::state::connected(&mut rt.state, client);
    let open = sent.try_recv().unwrap();
    assert_eq!(open["method"], "textDocument/didOpen");
    assert_eq!(open["params"]["textDocument"]["text"], "ab\ncd");
    let cursor = sent.try_recv().unwrap();
    assert_eq!((cursor["method"].as_str(), cursor["params"]["line"].as_u64()), (Some("rubric/cursor"), Some(1)));
    while sent.try_recv().is_ok() {}

    rt.ime(Ime::Commit("x".into()));
    rt.frame(1.0 / 60.0);
    let change = sent.try_recv().unwrap();
    assert_eq!(change["method"], "textDocument/didChange");
    assert_eq!(change["params"]["textDocument"]["version"], 2);
    assert_eq!(change["params"]["contentChanges"][0]["text"], "ab\ncdx");
    assert!(change["params"]["contentChanges"][0].get("range").is_none(), "the whole text, no range");
    assert!(sent.try_recv().is_err(), "the caret stayed on its line: no cursor sent");
}

#[test]
fn the_caret_moving_to_another_line_sends_it_once() {
    let mut rt = runtime("ab\ncd\nef", 0);
    let (client, sent) = rubric_app::lsp::Client::recording();
    rubric_app::state::connected(&mut rt.state, client);
    while sent.try_recv().is_ok() {}
    // The headless runtime has no window hooks; the app runs `moved` after each drawn frame.
    let frame = |rt: &mut Runtime<State>| {
        rt.frame(1.0 / 60.0);
        rubric_app::state::moved(&mut rt.state);
    };
    rt.key(KeyEvent { key: Key::Down, mods: Mods::default() });
    frame(&mut rt);
    frame(&mut rt);
    // Moving within the line sends nothing more.
    rt.key(KeyEvent { key: Key::Right, mods: Mods::default() });
    frame(&mut rt);
    frame(&mut rt);
    let lines: Vec<u64> = std::iter::from_fn(|| sent.try_recv().ok())
        .filter(|m| m["method"] == "rubric/cursor")
        .map(|m| m["params"]["line"].as_u64().unwrap())
        .collect();
    assert_eq!(lines, vec![1]);
}

fn with_ghost(text: &str, line: u32, pin: serde_json::Value) -> (Runtime<State>, std::sync::mpsc::Receiver<serde_json::Value>) {
    let end = rubric_app::position::line_range(text, line).end;
    let mut rt = runtime(text, end);
    let (client, sent) = rubric_app::lsp::Client::recording();
    rubric_app::state::connected(&mut rt.state, client);
    rubric_app::state::moved(&mut rt.state);
    let asked = std::iter::from_fn(|| sent.try_recv().ok()).find(|m| m["method"] == "textDocument/inlineCompletion").expect("asked");
    let id = asked["id"].as_i64().unwrap();
    let ch = rubric_app::position::line_char(text, end).1;
    let result = serde_json::json!([{ "insertText": " quote", "range": { "start": { "line": line, "character": ch }, "end": { "line": line, "character": ch } },
        "command": { "title": "Pin", "command": "rubric.pin", "arguments": [pin] } }]);
    rubric_app::state::incoming(&mut rt.state, rubric_app::lsp::Incoming::Response { id, result: Ok(result) });
    rt.frame(1.0 / 60.0);
    (rt, sent)
}

#[test]
fn tab_takes_the_pick_and_sends_the_change() {
    let (mut rt, sent) = with_ghost("a\n::: a quote\n:::", 1, serde_json::json!({ "line": 1, "text": "::: quote" }));
    assert!(rt.find("ghost").is_some(), "the pick shows");
    press(&mut rt, Key::Tab);
    assert_eq!(rt.state.edit.text, "a\n::: quote\n:::");
    assert!(rt.find("ghost").is_none());
    let change = std::iter::from_fn(|| sent.try_recv().ok()).find(|m| m["method"] == "textDocument/didChange").expect("a didChange");
    assert_eq!(change["params"]["contentChanges"][0]["text"], "a\n::: quote\n:::");
    assert!(editor_focused(&rt));
}

#[test]
fn a_pick_with_a_starter_draws_one_line_and_tab_puts_the_starter_in() {
    let text = "a\n::: three numbered steps\n:::\nbody";
    let end = rubric_app::position::line_range(text, 1).end;
    let mut rt = runtime(text, end);
    let (client, sent) = rubric_app::lsp::Client::recording();
    rubric_app::state::connected(&mut rt.state, client);
    rubric_app::state::moved(&mut rt.state);
    let asked = std::iter::from_fn(|| sent.try_recv().ok()).find(|m| m["method"] == "textDocument/inlineCompletion").expect("asked");
    let id = asked["id"].as_i64().unwrap();
    let ch = rubric_app::position::line_char(text, end).1;
    let show = " → steps\n### The first step\n\nWhat to do.";
    let result = serde_json::json!([{
        "insertText": show,
        "range": { "start": { "line": 1, "character": ch }, "end": { "line": 1, "character": ch } },
        "command": { "title": "Pin", "command": "rubric.pin", "arguments": [{ "line": 1, "text": "::: steps" }] }
    }]);
    rubric_app::state::incoming(&mut rt.state, rubric_app::lsp::Incoming::Response { id, result: Ok(result) });
    rt.frame(1.0 / 60.0);
    let shown = text_of(&rt, "ghost").expect("ghost drawn");
    assert_eq!(shown, " → steps");
    assert!(!shown.contains('\n'), "ghost text is one line: {shown:?}");
    press(&mut rt, Key::Tab);
    assert_eq!(rt.state.edit.text, "a\n::: steps\n### The first step\n\nWhat to do.\n:::\nbody");
}

#[test]
fn tab_on_the_offer_of_a_new_part_makes_the_line_and_asks_for_its_menu() {
    let (mut rt, sent) = with_ghost("::: some words\n:::", 0, serde_json::json!({ "line": 0, "text": "::: new: some words", "build": true }));
    assert!(rt.find("ghost").is_some(), "shown");
    while sent.try_recv().is_ok() {}
    press(&mut rt, Key::Tab);
    assert_eq!(rt.state.edit.text, "::: new: some words\n:::");
    let look = drafts(&sent);
    assert_eq!(look.len(), 1);
    assert_eq!((look[0]["params"]["line"].as_u64(), look[0]["params"].get("action")), (Some(0), None));
}

#[test]
fn an_answer_to_an_earlier_question_is_dropped() {
    let text = "::: a quote\n:::";
    let mut rt = runtime(text, 11);
    let (client, sent) = rubric_app::lsp::Client::recording();
    rubric_app::state::connected(&mut rt.state, client);
    rubric_app::state::moved(&mut rt.state);
    let id = std::iter::from_fn(|| sent.try_recv().ok()).find(|m| m["method"] == "textDocument/inlineCompletion").unwrap()["id"].as_i64().unwrap();
    rt.ime(Ime::Commit("s".into()));
    rt.frame(1.0 / 60.0);
    let result = serde_json::json!([{ "insertText": " quote", "range": { "start": { "line": 0, "character": 11 } } }]);
    rubric_app::state::incoming(&mut rt.state, rubric_app::lsp::Incoming::Response { id, result: Ok(result) });
    assert!(rt.state.ghost.is_none());
}

fn asks(sent: &std::sync::mpsc::Receiver<serde_json::Value>) -> Vec<i64> {
    std::iter::from_fn(|| sent.try_recv().ok())
        .filter(|m| m["method"] == "textDocument/inlineCompletion")
        .map(|m| m["id"].as_i64().unwrap())
        .collect()
}

/// A frame and what the app's `on_frame_drawn` does after it.
fn step(rt: &mut Runtime<State>) {
    rt.frame(1.0 / 60.0);
    rubric_app::state::moved(&mut rt.state);
    rt.frame(1.0 / 60.0);
}

#[test]
fn leaving_the_line_clears_the_pick_and_coming_back_asks_again() {
    let (mut rt, sent) = with_ghost("a\n::: a quote\n:::", 1, serde_json::json!({ "line": 1, "text": "::: quote" }));
    asks(&sent);
    rt.key(KeyEvent { key: Key::Up, mods: Mods::default() });
    step(&mut rt);
    assert!(rt.state.ghost.is_none());
    assert!(rt.find("ghost").is_none());
    rt.key(KeyEvent { key: Key::Down, mods: Mods::default() });
    rt.key(KeyEvent { key: Key::End, mods: Mods::default() });
    step(&mut rt);
    assert_eq!(asks(&sent).len(), 1, "asked again at the same version");
}

#[test]
fn an_answer_after_the_caret_left_the_line_is_dropped() {
    let text = "a\n::: a quote\n:::";
    let mut rt = runtime(text, 13);
    let (client, sent) = rubric_app::lsp::Client::recording();
    rubric_app::state::connected(&mut rt.state, client);
    let id = asks(&sent)[0];
    rt.key(KeyEvent { key: Key::Up, mods: Mods::default() });
    step(&mut rt);
    let result = serde_json::json!([{ "insertText": " quote", "range": { "start": { "line": 1, "character": 11 } } }]);
    rubric_app::state::incoming(&mut rt.state, rubric_app::lsp::Incoming::Response { id, result: Ok(result) });
    assert!(rt.state.ghost.is_none());
}

// More than one pick: the list of picks.

const PICKED: [(&str, &str); 3] = [(" → quote", "::: quote"), (" → testimonial", "::: testimonial"), (" → callout kind=warning", "::: callout kind=warning")];

/// The caret at the end of `line` of `text` (front matter and all), and the server's answer with
/// one item a pick (`show`, pin text) in `picks`, in whole-file lines.
fn with_picks_in(file: &str, line: u32, picks: &[(&str, &str)]) -> (Runtime<State>, std::sync::mpsc::Receiver<Value>) {
    let mut rt = runtime(file, 0);
    let shift = rubric_app::state::line_shift(&rt.state);
    let end = rubric_app::position::line_range(&rt.state.edit.text, line).end;
    let ch = rubric_app::position::line_char(&rt.state.edit.text, end).1;
    let (client, sent) = rubric_app::lsp::Client::recording();
    rubric_app::state::connected(&mut rt.state, client);
    rt.update(|s, _| {
        s.edit.set_caret(end);
        rubric_app::state::moved(s);
    });
    let asked = std::iter::from_fn(|| sent.try_recv().ok()).find(|m| m["method"] == "textDocument/inlineCompletion").expect("asked");
    let at = line + shift;
    let items: Vec<Value> = picks.iter().map(|(show, pin)| json!({ "insertText": show, "range": { "start": { "line": at, "character": ch }, "end": { "line": at, "character": ch } },
        "command": { "title": "Pin", "command": "rubric.pin", "arguments": [{ "line": at, "text": pin }] } })).collect();
    tell(&mut rt, Incoming::Response { id: asked["id"].as_i64().unwrap(), result: Ok(Value::Array(items)) });
    while sent.try_recv().is_ok() {}
    (rt, sent)
}

fn with_picks() -> (Runtime<State>, std::sync::mpsc::Receiver<Value>) {
    with_picks_in("a\n::: a warning\n:::", 1, &PICKED)
}

/// The `index` of each `rubric/choose` sent, `None` for one that clears it.
fn chosen(sent: &std::sync::mpsc::Receiver<Value>) -> Vec<Option<u64>> {
    sent_to(sent, "rubric/choose").iter().map(|m| m["params"]["index"].as_u64()).collect()
}

fn ghost_shows(rt: &Runtime<State>, at: usize) -> bool {
    text_of(rt, "ghost").as_deref() == Some(rubric_app::ghost::line(PICKED[at].0)) && rt.state.ghost.as_ref().is_some_and(|g| g.at == at)
}

fn active_row(rt: &Runtime<State>) -> Option<String> {
    rt.state.panels.last().and_then(|p| p.active_id()).map(str::to_string)
}

fn ctrl_key(rt: &mut Runtime<State>, c: char) {
    rt.key(KeyEvent { key: Key::Command(c), mods: Mods { cmd: true, ctrl: true, ..Mods::default() } });
    rt.frame(1.0 / 60.0);
}

#[test]
fn two_picks_or_more_open_their_list_and_one_opens_none() {
    let (rt, _sent) = with_picks();
    assert_eq!(top(&rt).as_deref(), Some(rubric_app::inline::PICKS));
    assert_eq!(rows(&rt), ["pick:0", "pick:1", "pick:2"]);
    assert_eq!(active_row(&rt).as_deref(), Some("pick:0"));
    assert!(ghost_shows(&rt, 0));

    let (rt, _sent) = with_ghost("a\n::: a quote\n:::", 1, json!({ "line": 1, "text": "::: quote" }));
    assert!(rt.find("ghost").is_some());
    assert!(rt.state.panels.is_empty());
}

#[test]
fn down_up_and_ctrl_j_k_step_the_pick_on_the_line_and_in_the_page() {
    let (mut rt, sent) = with_picks();
    press(&mut rt, Key::Down);
    assert!(ghost_shows(&rt, 1));
    assert_eq!(active_row(&rt).as_deref(), Some("pick:1"));
    press(&mut rt, Key::Up);
    press(&mut rt, Key::Up);
    assert!(ghost_shows(&rt, 2), "Up from the first wraps to the last");
    ctrl_key(&mut rt, 'j');
    assert!(ghost_shows(&rt, 0), "Down from the last wraps to the first");
    ctrl_key(&mut rt, 'k');
    assert!(ghost_shows(&rt, 2));
    assert_eq!(chosen(&sent), [Some(1), Some(0), Some(2), Some(0), Some(2)]);
    assert_eq!(rt.state.edit.text, "a\n::: a warning\n:::", "stepping changes no writing");
    assert_eq!(rt.state.edit.range().1, 15, "the caret stays at the line's end");
}

#[test]
fn ctrl_j_steps_the_picks_in_vims_insert() {
    let (mut rt, sent) = with_picks();
    rt.update(|s, _| rubric_app::state::set_vim(s, true));
    press(&mut rt, Key::Text("a".into()));
    assert_eq!(rt.state.vim.mode, rubric_app::vim::Mode::Insert);
    rt.update(|s, _| rubric_app::inline::changed(s));
    ctrl_key(&mut rt, 'j');
    assert!(ghost_shows(&rt, 1));
    assert_eq!(chosen(&sent), [Some(1)]);
    press(&mut rt, Key::Escape);
    assert_eq!(rt.state.vim.mode, rubric_app::vim::Mode::Normal, "Esc is Vim's in Insert");
    assert!(rt.state.ghost.is_none() && rt.state.panels.is_empty());
    assert_eq!(chosen(&sent), [None], "the page goes back to the first pick");
}

#[test]
fn a_moved_pick_shifts_its_line_past_the_front_matter() {
    let file = "---\ntitle: \"Coast walk\"\ndraft: true\n---\n\nLine zero.\n::: a warning\n:::\n";
    let (mut rt, sent) = with_picks_in(file, 1, &PICKED);
    let shift = rubric_app::state::line_shift(&rt.state);
    assert!(shift > 0);
    press(&mut rt, Key::Down);
    let msg = sent_to(&sent, "rubric/choose");
    assert_eq!((msg[0]["params"]["line"].as_u64(), msg[0]["params"]["index"].as_u64()), (Some(1 + shift as u64), Some(1)));
    press(&mut rt, Key::Tab);
    assert_eq!(rt.state.edit.text, "Line zero.\n::: testimonial\n:::\n");
}

#[test]
fn tab_return_and_a_press_take_the_pick_shown() {
    let (mut rt, sent) = with_picks();
    press(&mut rt, Key::Down);
    press(&mut rt, Key::Tab);
    assert_eq!(rt.state.edit.text, "a\n::: testimonial\n:::");
    assert!(rt.state.panels.is_empty() && rt.find("ghost").is_none());
    let change = sent_to(&sent, "textDocument/didChange");
    assert!(!change.is_empty(), "the change is sent");

    let (mut rt, _sent) = with_picks();
    press(&mut rt, Key::Down);
    press(&mut rt, Key::Down);
    press(&mut rt, Key::Enter);
    assert_eq!(rt.state.edit.text, "a\n::: callout kind=warning\n:::", "Return takes the pick, no new line");

    let (mut rt, _sent) = with_picks();
    click(&mut rt, &rubric_app::look::row_key(rubric_app::inline::PICKS, "pick:1"));
    assert_eq!(rt.state.edit.text, "a\n::: testimonial\n:::");
    assert!(editor_focused(&rt));
}

#[test]
fn hovering_a_pick_shows_it() {
    let (mut rt, sent) = with_picks();
    settle(&mut rt);
    let (x, y) = rt.find(&rubric_app::look::row_key(rubric_app::inline::PICKS, "pick:2")).expect("row drawn");
    rt.pointer_move(x, y);
    rt.frame(1.0 / 60.0);
    assert!(ghost_shows(&rt, 2));
    assert_eq!(chosen(&sent), [Some(2)]);
    assert_eq!(rt.state.edit.text, "a\n::: a warning\n:::");
}

#[test]
fn esc_closes_the_picks_and_the_page_goes_back_to_the_first() {
    let (mut rt, sent) = with_picks();
    press(&mut rt, Key::Down);
    press(&mut rt, Key::Escape);
    assert!(rt.state.panels.is_empty());
    assert!(rt.find("ghost").is_none());
    assert_eq!(rt.state.edit.text, "a\n::: a warning\n:::");
    assert_eq!(chosen(&sent), [Some(1), None]);

    // Never moved: the page shows the first already, and nothing is sent.
    let (mut rt, sent) = with_picks();
    press(&mut rt, Key::Escape);
    assert!(rt.state.panels.is_empty());
    assert!(chosen(&sent).is_empty());
}

#[test]
fn typing_goes_to_the_writing_and_the_caret_leaving_clears_the_choice() {
    let (mut rt, sent) = with_picks();
    press(&mut rt, Key::Down);
    rt.ime(Ime::Commit("s".into()));
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.edit.text, "a\n::: a warnings\n:::");
    assert!(rt.state.ghost.is_none());
    assert_eq!(chosen(&sent), [Some(1), None]);

    let (mut rt, sent) = with_picks();
    press(&mut rt, Key::Down);
    caret_to(&mut rt, 0);
    assert!(rt.state.ghost.is_none() && rt.state.panels.is_empty());
    assert_eq!(chosen(&sent), [Some(1), None]);
}

// The `new:` line's menu.

use rubric_app::lsp::Incoming;
use serde_json::{Value, json};

fn drafts(sent: &std::sync::mpsc::Receiver<Value>) -> Vec<Value> {
    std::iter::from_fn(|| sent.try_recv().ok()).filter(|m| m["method"] == "rubric/draft").collect()
}

fn peeks(sent: &std::sync::mpsc::Receiver<Value>) -> Vec<Value> {
    std::iter::from_fn(|| sent.try_recv().ok()).filter(|m| m["method"] == "rubric/peek").map(|m| m["params"]["part"].clone()).collect()
}

/// The caret at the end of `line` of `text`, a server connected, and nothing sent yet read.
fn on_line(text: &str, line: u32) -> (Runtime<State>, std::sync::mpsc::Receiver<Value>) {
    let mut rt = runtime(text, rubric_app::position::line_range(text, line).end);
    let (client, sent) = rubric_app::lsp::Client::recording();
    rubric_app::state::connected(&mut rt.state, client);
    rubric_app::state::moved(&mut rt.state);
    while sent.try_recv().is_ok() {}
    (rt, sent)
}

/// Tab, then the server's view for the line: the menu is open.
fn with_menu(text: &str, line: u32, view: Value) -> (Runtime<State>, std::sync::mpsc::Receiver<Value>) {
    let (mut rt, sent) = on_line(text, line);
    press(&mut rt, Key::Tab);
    let look = drafts(&sent);
    assert_eq!(look.len(), 1, "Tab asks for the line's view");
    assert!(look[0]["params"].get("action").is_none());
    answer(&mut rt, &look[0], view);
    (rt, sent)
}

fn answer(rt: &mut Runtime<State>, request: &Value, result: Value) {
    tell(rt, Incoming::Response { id: request["id"].as_i64().unwrap(), result: Ok(result) });
    rt.frame(1.0 / 60.0);
}

/// A message from the server, as the app takes it: in an update, so the view runs again.
fn tell(rt: &mut Runtime<State>, m: Incoming) {
    rt.update(|s, tx| {
        rubric_app::state::incoming(s, m);
        rubric_app::state::follow_up(s, tx);
    });
    rt.frame(1.0 / 60.0);
}

/// The caret put elsewhere, and what the app's `on_frame_drawn` does about it.
fn caret_to(rt: &mut Runtime<State>, byte: usize) {
    rt.update(|s, _| s.edit.set_caret(byte));
    rt.frame(1.0 / 60.0);
    rt.update_if(|s, _| rubric_app::state::moved(s));
    rt.frame(1.0 / 60.0);
}

/// The ids of the rows of the top panel that take the focus.
fn rows(rt: &Runtime<State>) -> Vec<String> {
    rt.state.panels.last().map(|p| p.rows.iter().filter(|r| r.takes_focus()).filter_map(|r| r.id().map(str::to_string)).collect()).unwrap_or_default()
}

fn top(rt: &Runtime<State>) -> Option<String> {
    rt.state.panels.last().map(|p| p.id.clone())
}

fn settle(rt: &mut Runtime<State>) {
    for _ in 0..30 {
        rt.frame(1.0 / 60.0);
        if let Some(slide) = rt.state.view_slide.get()
            && let Some((rect, _)) = rt.presented("page")
        {
            let held = slide.holds_under();
            rubric_app::state::page_presented(&rt.state, rect, rt.window_scale());
            if held && rt.state.view_slide.get().is_none() {
                rt.update(|_, tx| tx.instant());
                rt.frame(1.0 / 60.0);
            }
        }
    }
}

/// The center of the control whose accessible name is `name` (an icon with no words finds this
/// way, as assistive technology does).
fn named(rt: &Runtime<State>, name: &str) -> Option<(f32, f32)> {
    named_in(rt, name, [0.0, 0.0, f32::MAX, f32::MAX])
}

/// `named`, for the control whose center is inside `area` (x, y, w, h).
fn named_in(rt: &Runtime<State>, name: &str, area: [f32; 4]) -> Option<(f32, f32)> {
    rt.elements().into_iter()
        .filter(|e| !e.exiting && e.role == "button" && e.label.as_deref() == Some(name))
        .map(|e| (e.rect[0] + e.rect[2] / 2.0, e.rect[1] + e.rect[3] / 2.0))
        .find(|&(x, y)| x >= area[0] && x <= area[0] + area[2] && y >= area[1] && y <= area[1] + area[3])
}

/// Presses the control named `name` (`named`).
fn press_named(rt: &mut Runtime<State>, name: &str) {
    settle(rt);
    let (x, y) = named(rt, name).unwrap_or_else(|| panic!("{name} is drawn"));
    rt.pointer_move(x, y);
    rt.frame(1.0 / 60.0);
    rt.pointer_down(x, y);
    rt.frame(1.0 / 60.0);
    rt.pointer_up(x, y);
    rt.frame(1.0 / 60.0);
}

fn click(rt: &mut Runtime<State>, key: &str) {
    settle(rt);
    let (x, y) = rt.find(key).unwrap_or_else(|| panic!("{key} is drawn"));
    rt.pointer_move(x, y);
    rt.frame(1.0 / 60.0);
    rt.pointer_down(x, y);
    rt.frame(1.0 / 60.0);
    rt.pointer_up(x, y);
    rt.frame(1.0 / 60.0);
}

const NEW: &str = "before\n::: new: a tide clock\n:::\nafter";
const READY: fn() -> Value = || json!({ "words": "a tide clock", "status": "ready", "name": "tide-clock", "drafter": "opus, low" });

#[test]
fn tab_on_a_new_line_opens_its_menu_and_return_drafts() {
    let (mut rt, sent) = with_menu(NEW, 1, json!({ "words": "a tide clock", "drafter": "opus, low" }));
    assert_eq!(rows(&rt), ["build"]);
    assert!(rt.find("panel-0").is_some(), "the menu is drawn");
    assert!(editor_focused(&rt), "the editor keeps the focus");
    press(&mut rt, Key::Enter);
    let built = drafts(&sent);
    assert_eq!(built.len(), 1);
    assert_eq!((built[0]["params"]["action"].as_str(), built[0]["params"]["line"].as_u64()), (Some("build"), Some(1)));
    assert!(built[0]["params"].get("drafter").is_none(), "the writer's default drafts it");
    assert!(rt.state.panels.is_empty());
    assert_eq!(rt.state.edit.text, NEW, "Return went to the menu, not the text");
}

#[test]
fn the_menu_is_drawn_inside_the_writing_pane() {
    let (mut rt, _sent) = with_menu(NEW, 1, json!({ "words": "a tide clock" }));
    settle(&mut rt);
    let menu = rt.elements().into_iter().find(|e| e.key.as_deref() == Some("panel-0")).expect("drawn");
    let divider = rt.find("divider").unwrap().0;
    assert!(menu.rect[0] >= 0.0 && menu.rect[0] + menu.rect[2] <= divider, "{:?} left of the divider at {divider}", menu.rect);
}

#[test]
fn down_moves_in_the_menu_and_leaves_the_caret_where_it_was() {
    let (mut rt, sent) = with_menu(NEW, 1, READY());
    let caret = rt.state.edit.range();
    press(&mut rt, Key::Down);
    assert_eq!(rt.state.edit.range(), caret);
    assert_eq!(rt.state.panels[0].active_id(), Some("reroll"));
    press(&mut rt, Key::Enter);
    let reroll = drafts(&sent);
    assert_eq!((reroll[0]["params"]["action"].as_str(), reroll[0]["params"]["change"].as_str()), (Some("reroll"), Some("")));
}

#[test]
fn a_press_on_a_row_chooses_it_and_typing_stays_in_the_writing() {
    let (mut rt, sent) = with_menu(NEW, 1, READY());
    click(&mut rt, &rubric_app::look::row_key("draft", "cancel"));
    assert_eq!(drafts(&sent)[0]["params"]["action"], "cancel");
    assert!(rt.state.panels.is_empty());
    assert!(editor_focused(&rt));
}

#[test]
fn a_rows_key_chooses_it_from_another_row() {
    let (mut rt, sent) = with_menu(NEW, 1, READY());
    press(&mut rt, Key::Down);
    press(&mut rt, Key::Down);
    cmd(&mut rt, Key::Command('r'));
    assert_eq!(drafts(&sent)[0]["params"]["action"], "reroll");
}

#[test]
fn a_typed_letter_closes_the_menu_and_lands_in_the_text() {
    let (mut rt, sent) = with_menu(NEW, 1, json!({ "words": "a tide clock" }));
    press(&mut rt, Key::Text("s".into()));
    assert!(rt.state.panels.is_empty());
    assert!(rt.find("panel-0").is_none());
    assert_eq!(rt.state.edit.text, "before\n::: new: a tide clocks\n:::\nafter");
    assert!(drafts(&sent).is_empty(), "nothing was chosen");
}

#[test]
fn esc_closes_the_menu_and_the_caret_leaving_the_line_does_too() {
    let (mut rt, _sent) = with_menu(NEW, 1, json!({ "words": "a tide clock" }));
    press(&mut rt, Key::Escape);
    assert!(rt.state.panels.is_empty());
    assert_eq!(rt.state.edit.text, NEW);

    let (mut rt, _sent) = with_menu(NEW, 1, json!({ "words": "a tide clock" }));
    caret_to(&mut rt, 0);
    assert!(rt.state.panels.is_empty());
}

#[test]
fn a_view_that_comes_after_the_caret_left_opens_nothing() {
    let (mut rt, sent) = on_line(NEW, 1);
    press(&mut rt, Key::Tab);
    let look = drafts(&sent);
    caret_to(&mut rt, 0);
    answer(&mut rt, &look[0], json!({ "words": "a tide clock" }));
    assert!(rt.state.panels.is_empty());
}

#[test]
fn keep_asks_nothing_and_puts_the_answers_line_in_place_as_one_undo() {
    let (mut rt, sent) = with_menu(NEW, 1, READY());
    assert_eq!(rows(&rt), ["keep", "reroll", "notes", "cancel"]);
    press(&mut rt, Key::Enter);
    let keep = drafts(&sent);
    assert_eq!((keep[0]["params"]["action"].as_str(), keep[0]["params"]["global"].as_bool()), (Some("keep"), Some(false)));
    assert!(rt.state.panels.is_empty(), "kept for the site, nothing asked");
    // A line typed above while the server worked: the answer follows the line down.
    rt.state.edit.set_caret(0);
    rt.ime(Ime::Commit("x\n".into()));
    rt.frame(1.0 / 60.0);
    let version = rt.state.version;
    answer(&mut rt, &keep[0], json!({ "replace": "::: tide-clock", "part": { "name": "tide-clock", "settings": [] } }));
    assert_eq!(rt.state.edit.text, "x\nbefore\n::: tide-clock\n:::\nafter");
    assert_eq!(rt.state.version, version + 1, "the server is told");
    assert!(rt.state.flash.as_ref().is_some_and(|f| f.0.fact.contains("Tide clock")), "kept is said");
    rt.state.edit.undo();
    assert_eq!(rt.state.edit.text, "x\nbefore\n::: new: a tide clock\n:::\nafter");
}

#[test]
fn an_answer_nothing_asked_for_is_ignored_and_an_error_is_said() {
    let (mut rt, sent) = with_menu(NEW, 1, READY());
    tell(&mut rt, Incoming::Response { id: 9999, result: Ok(json!({ "replace": "::: wrong" })) });
    assert_eq!(rt.state.edit.text, NEW);
    rt.update(|s, _| { s.panels[0].focus("cancel"); });
    press(&mut rt, Key::Enter);
    let cancel = drafts(&sent);
    answer(&mut rt, &cancel[0], json!({ "error": "no draft here" }));
    assert_eq!(rt.state.edit.text, NEW);
    assert!(rt.state.flash.as_ref().is_some_and(|f| f.0.fact.contains("draft here")));
}

#[test]
fn similar_parts_peek_each_row_and_choosing_uses_the_part() {
    let near = json!([{ "name": "quote", "description": "A quote", "own": false }, { "name": "aside", "description": "An aside", "own": true }]);
    let (mut rt, sent) = with_menu(NEW, 1, json!({ "words": "a tide clock", "near": near }));
    assert_eq!(rows(&rt), ["build", "near"]);
    press(&mut rt, Key::Down);
    press(&mut rt, Key::Right);
    assert_eq!((top(&rt).as_deref(), rows(&rt)), (Some("near"), vec!["quote".to_string(), "aside".to_string()]));
    assert_eq!(peeks(&sent), [json!("quote")], "the first is drawn at once");
    press(&mut rt, Key::Down);
    press(&mut rt, Key::Down);
    assert_eq!(peeks(&sent), [json!("aside")], "one for the row moved to, none at the end");
    press(&mut rt, Key::Escape);
    assert_eq!(peeks(&sent), [Value::Null], "Esc ends the look");
    assert_eq!(top(&rt).as_deref(), Some("draft"), "and goes back to the menu");
    press(&mut rt, Key::Enter);
    peeks(&sent);
    press(&mut rt, Key::Down);
    press(&mut rt, Key::Enter);
    let all: Vec<Value> = std::iter::from_fn(|| sent.try_recv().ok()).collect();
    let used = all.iter().find(|m| m["method"] == "rubric/draft").expect("use is sent");
    assert_eq!((used["params"]["action"].as_str(), used["params"]["part"].as_str()), (Some("use"), Some("aside")));
}

#[test]
fn a_typed_letter_in_similar_parts_ends_the_look() {
    let near = json!([{ "name": "quote", "description": "A quote", "own": false }]);
    let (mut rt, sent) = with_menu(NEW, 1, json!({ "words": "a tide clock", "near": near }));
    press(&mut rt, Key::Down);
    press(&mut rt, Key::Enter);
    peeks(&sent);
    press(&mut rt, Key::Text("s".into()));
    assert!(rt.state.panels.is_empty());
    assert_eq!(peeks(&sent), [Value::Null]);
}

#[test]
fn notes_typed_for_a_reroll_go_with_it_and_not_into_the_writing() {
    let (mut rt, sent) = with_menu(NEW, 1, READY());
    press(&mut rt, Key::Down);
    press(&mut rt, Key::Down);
    press(&mut rt, Key::Enter);
    rt.frame(1.0 / 60.0);
    assert_eq!(top(&rt).as_deref(), Some("notes"));
    assert!(editor_focused(&rt), "reaching the field moves no focus");
    rt.ime(Ime::Commit("name it tide-two".into()));
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.edit.text, NEW);
    assert!(field_focused(&rt), "typed on, the field has the keys");
    press(&mut rt, Key::Enter);
    let reroll = drafts(&sent);
    assert_eq!((reroll[0]["params"]["action"].as_str(), reroll[0]["params"]["change"].as_str()), (Some("reroll"), Some("name it tide-two")));
    rt.frame(1.0 / 60.0);
    assert!(editor_focused(&rt), "typing goes to the writing again");
    assert!(rt.state.panels.is_empty());
}

#[test]
fn esc_in_the_notes_goes_back_to_the_menu_and_sends_nothing() {
    let (mut rt, sent) = with_menu(NEW, 1, READY());
    rt.update(|s, _| { s.panels[0].focus("notes"); });
    press(&mut rt, Key::Enter);
    rt.frame(1.0 / 60.0);
    rt.ime(Ime::Commit("words".into()));
    press(&mut rt, Key::Escape);
    rt.frame(1.0 / 60.0);
    assert_eq!(top(&rt).as_deref(), Some("draft"));
    assert!(editor_focused(&rt));
    assert!(drafts(&sent).is_empty());
}

const TAKES: fn() -> Value = || json!({ "words": "a tide clock", "status": "ready", "name": "tide-clock", "take": 2, "takes": 3,
    "list": [{ "at": 1, "by": "opus, low" }, { "at": 2, "by": "sonnet, low", "change": "bigger" }, { "at": 3 }] });

fn takes_open() -> (Runtime<State>, std::sync::mpsc::Receiver<Value>) {
    let (mut rt, sent) = with_menu(NEW, 1, TAKES());
    assert_eq!(rows(&rt), ["keep", "reroll", "notes", "takes", "cancel"]);
    rt.update(|s, _| { s.panels[0].focus("takes"); });
    press(&mut rt, Key::Enter);
    assert_eq!(top(&rt).as_deref(), Some("takes"));
    assert_eq!(rt.state.panels[1].active_id(), Some("take-2"), "the focus on the take shown");
    (rt, sent)
}

#[test]
fn moving_in_takes_sends_one_take_a_row_and_esc_sends_the_one_shown_first() {
    let (mut rt, sent) = takes_open();
    assert!(drafts(&sent).is_empty(), "opening asks for nothing");
    press(&mut rt, Key::Down);
    press(&mut rt, Key::Down);
    press(&mut rt, Key::Up);
    press(&mut rt, Key::Up);
    let to: Vec<u64> = drafts(&sent).iter().map(|m| {
        assert_eq!(m["params"]["action"], "take");
        m["params"]["to"].as_u64().unwrap()
    }).collect();
    assert_eq!(to, [3, 2, 1], "one a row moved to, none at the end");
    press(&mut rt, Key::Escape);
    let back = drafts(&sent);
    assert_eq!((back.len(), back[0]["params"]["to"].as_u64()), (1, Some(2)));
    assert_eq!(top(&rt).as_deref(), Some("draft"));
}

#[test]
fn return_in_takes_stays_on_that_take() {
    let (mut rt, sent) = takes_open();
    press(&mut rt, Key::Down);
    let moved = drafts(&sent);
    answer(&mut rt, &moved[0], json!({ "words": "a tide clock", "status": "ready", "name": "tide-three", "take": 3, "takes": 3 }));
    press(&mut rt, Key::Enter);
    assert!(drafts(&sent).is_empty(), "nothing more is sent");
    assert_eq!(top(&rt).as_deref(), Some("draft"));
    assert_eq!(rt.state.view.as_ref().unwrap().view.take, Some(3));
}

#[test]
fn moving_in_takes_leaves_the_check_on_the_take_chosen_when_it_opened() {
    let mut third = TAKES();
    third["take"] = json!(3);
    let (mut rt, sent) = with_menu(NEW, 1, third.clone());
    rt.update(|s, _| { s.panels[0].focus("takes"); });
    press(&mut rt, Key::Enter);
    assert_eq!(rt.state.panels[1].active_id(), Some("take-3"));
    for to in [2, 1] {
        press(&mut rt, Key::Up);
        let moved = drafts(&sent);
        assert_eq!(moved[0]["params"]["to"].as_u64(), Some(to));
        let mut shown = third.clone();
        shown["take"] = json!(to);
        answer(&mut rt, &moved[0], shown);
        rt.frame(1.0 / 60.0);
    }
    assert_eq!(rt.state.panels[1].active_id(), Some("take-1"), "the focus moved");
    let checked: Vec<String> = rt.state.panels[1].rows.iter().filter_map(|r| match r {
        Row::Item(i) if i.check => Some(i.id.clone()),
        _ => None,
    }).collect();
    assert_eq!(checked, ["take-3"], "the check stays on the take chosen");
}

fn offer(rt: &mut Runtime<State>, sent: &std::sync::mpsc::Receiver<Value>, harness: &str, models: &[&str], efforts: &[&str]) {
    let all: Vec<Value> = std::iter::from_fn(|| sent.try_recv().ok()).collect();
    for m in &all {
        match m["method"].as_str() {
            Some("rubric/harnesses") => answer(rt, m, json!([{ "name": "claude", "version": "2.1" }, { "name": "opencode", "version": null }])),
            Some("rubric/drafter") => {
                let steps: serde_json::Map<String, Value> = models.iter().map(|m| (m.to_string(), json!(efforts))).collect();
                answer(rt, m, json!({ "harness": harness, "model": "opus", "effort": "low", "short": "opus, low",
                    "harnesses": ["claude", "opencode"], "models": models, "efforts": efforts, "steps": steps }))
            }
            _ => {}
        }
    }
}

#[test]
fn a_drafter_chosen_rides_on_that_lines_build_and_reroll_and_not_on_the_next_lines() {
    let two = "::: new: a tide clock\n:::\n::: new: a bell\n:::";
    let (mut rt, sent) = with_menu(two, 0, json!({ "words": "a tide clock", "drafter": "opus, low" }));
    press(&mut rt, Key::Right);
    offer(&mut rt, &sent, "claude", &["opus", "sonnet"], &["low", "medium", "high"]);
    assert_eq!(top(&rt).as_deref(), Some("drafter"));
    // The keys start on the chosen model: Down to Sonnet, Return chooses it.
    press(&mut rt, Key::Down);
    press(&mut rt, Key::Enter);
    // Tab to the effort; Right twice steps it from low to high.
    press(&mut rt, Key::Tab);
    assert_eq!(chooser_of(&rt).map(|c| c.nav.zone), Some(rubric_app::chooser::Zone::Effort));
    press(&mut rt, Key::Right);
    press(&mut rt, Key::Right);
    assert!(
        rt.state.panels[0].rows.iter().any(|r| matches!(r, rubric_app::panel::Row::Item(i)
            if i.note_of.as_ref().is_some_and(|n| n.name == "Sonnet" && n.bars == Some(vec![true, true, true])))),
        "the row names the model chosen and its effort"
    );
    assert_eq!(rt.state.choice.as_ref().and_then(|(_, c)| c.effort.as_deref()), Some("high"), "the effort chosen is kept");
    press(&mut rt, Key::Escape);
    assert!(drafts(&sent).is_empty(), "choosing sends no draft");
    press(&mut rt, Key::Enter);
    let built = drafts(&sent);
    assert_eq!(built[0]["params"]["action"], "build");
    assert_eq!(built[0]["params"]["drafter"], json!({ "harness": "claude", "model": "sonnet", "effort": "high" }));

    // The same line ready: its reroll carries it too.
    press(&mut rt, Key::Tab);
    let look = drafts(&sent);
    answer(&mut rt, &look[0], READY());
    press(&mut rt, Key::Down);
    press(&mut rt, Key::Enter);
    assert_eq!(drafts(&sent)[0]["params"]["drafter"]["model"], "sonnet");

    // The next line starts from the default.
    caret_to(&mut rt, "::: new: a tide clock\n:::\n::: new: a bell".len());
    press(&mut rt, Key::Tab);
    let look = drafts(&sent);
    answer(&mut rt, &look[0], json!({ "words": "a bell", "drafter": "opus, low" }));
    press(&mut rt, Key::Enter);
    assert!(drafts(&sent)[0]["params"].get("drafter").is_none());
}

#[test]
fn the_draft_row_names_the_model_and_has_no_tip() {
    let (mut rt, _sent) = with_menu(NEW, 1, json!({ "words": "a tide clock", "drafter": "opus, low", "drafterTool": "Claude Code" }));
    let row = rubric_app::look::row_key(rubric_app::draft::MENU, "build");
    assert!(named(&rt, "Opus").is_some(), "the model alone, pressable");
    let chip = rt.elements().into_iter().find(|e| e.key.as_deref() == Some("chip-0-0")).unwrap();
    assert_eq!(chip.border_color, None, "no border");
    let r = rect_of(&rt, &row);
    rt.pointer_move(r[0] + 20.0, r[1] + r[3] / 2.0);
    for _ in 0..40 {
        rt.frame(1.0 / 60.0);
    }
    assert!(shown_tip(&rt).is_none(), "the row has no tip (David, R4)");
    assert!(!rt.elements().into_iter().filter_map(|e| e.key).any(|k| k.starts_with("tip-at-") && k.ends_with("-build")), "no tip anchor on the row");
}

/// The chooser at the caret, when open.
fn chooser_of(rt: &Runtime<State>) -> Option<&rubric_app::chooser::Chooser> {
    rt.state.panels.get(1).and_then(|p| p.chooser.as_deref())
}

/// The chooser's model rows drawn at the caret, by key.
fn model_rows(rt: &Runtime<State>) -> Vec<String> {
    rt.elements().into_iter().filter(|e| !e.exiting).filter_map(|e| e.key).filter(|k| k.starts_with("drafter-model-") && k != "drafter-model-check").collect()
}

#[test]
fn choosing_another_tool_in_the_drafters_panel_never_leaves_the_last_tools_models_to_press() {
    let (mut rt, sent) = with_menu(NEW, 1, json!({ "words": "a tide clock", "drafter": "opus, low" }));
    press(&mut rt, Key::Right);
    let both = json!([{ "name": "claude", "version": "2.1" }, { "name": "opencode", "version": "1.2" }]);
    let models = |m: &[&str]| json!({ "harness": "claude", "model": "opus", "effort": "low", "short": "opus, low", "models": m, "efforts": ["low"] });
    for m in std::iter::from_fn(|| sent.try_recv().ok()).collect::<Vec<_>>() {
        match m["method"].as_str() {
            Some("rubric/harnesses") => answer(&mut rt, &m, both.clone()),
            Some("rubric/drafter") => answer(&mut rt, &m, models(&["opus", "sonnet"])),
            _ => {}
        }
    }
    settle(&mut rt);
    assert!(model_rows(&rt).contains(&"drafter-model-claude-opus".to_string()), "{:?}", model_rows(&rt));
    let opus = rect_of(&rt, "drafter-model-claude-opus");

    // OpenCode chosen: before its answer, Claude's models are gone and nothing in their place
    // takes a press.
    click(&mut rt, "drafter-tool-opencode");
    let asked = sent_to(&sent, "rubric/drafter");
    assert_eq!(asked.last().unwrap()["params"]["harness"], "opencode");
    assert!(model_rows(&rt).is_empty(), "{:?}", model_rows(&rt));
    assert!(rt.find("drafter-models-loading").is_some());
    rt.pointer_down(opus[0] + 20.0, opus[1] + opus[3] / 2.0);
    rt.pointer_up(opus[0] + 20.0, opus[1] + opus[3] / 2.0);
    rt.frame(1.0 / 60.0);
    assert!(sent_to(&sent, "rubric/drafter").is_empty(), "pressing where Opus was asks nothing");
    assert!(rt.state.choice.is_none(), "looking chooses nothing");

    // Its models arrive; back to Claude Code, whose models show at once, before any answer.
    answer(&mut rt, asked.last().unwrap(), models(&["openai/gpt-6"]));
    settle(&mut rt);
    assert!(model_rows(&rt).contains(&"drafter-model-opencode-openai/gpt-6".to_string()));
    assert!(rt.state.choice.is_none());
    click(&mut rt, "drafter-tool-claude");
    let rows = model_rows(&rt);
    assert!(rows.contains(&"drafter-model-claude-opus".to_string()) && !rows.iter().any(|r| r.contains("gpt-6")), "{rows:?}");
}

#[test]
fn choosing_another_tool_in_settings_never_leaves_the_last_tools_models_to_press() {
    let cfg = config("s11-models-loading");
    let mut rt = settings_runtime(&cfg, false);
    open_drafting(&mut rt);
    let picked = std::rc::Rc::new(std::cell::RefCell::new(Vec::<String>::new()));
    let queried = std::rc::Rc::new(std::cell::RefCell::new(Vec::<String>::new()));
    let (pk, q) = (picked.clone(), queried.clone());
    let loads = std::rc::Rc::new(std::cell::RefCell::new(Vec::<String>::new()));
    let l = loads.clone();
    rt.update(move |s, tx| {
        let mut snap = rubric_app::state::settings_snapshot(&State::open(PathBuf::from("/nonexistent/p.md"), String::new()));
        snap.config_dir = s.config_dir.clone();
        snap.has_server = true;
        snap.tools = rubric_app::draft::Tool::list(&json!([{ "name": "claude", "version": "2.1" }, { "name": "opencode", "version": "1.2" }]));
        snap.harness = "claude".into();
        snap.model = Some("opus".into());
        snap.models = vec!["opus".into(), "sonnet".into()];
        snap.models_by_tool.insert("claude".into(), rubric_app::draft::Kept { models: snap.models.clone(), ..Default::default() });
        s.apply_snapshot(snap, tx);
        s.on_set_drafter = Some(Box::new(move |_, m, _| pk.borrow_mut().push(m.unwrap_or_default())));
        s.on_drafter_query = Some(Box::new(move |h, _| q.borrow_mut().push(h)));
        s.on_tool_models = Some(Box::new(move |h| l.borrow_mut().push(h)));
    });
    rt.frame(1.0 / 60.0);
    let sonnet_key = rubric_app::chooser::model_key("settings", "claude", "sonnet");
    let sonnet = rt.elements().into_iter().find(|e| e.key.as_deref() == Some(sonnet_key.as_str())).expect("Sonnet's row").rect;

    // OpenCode looked at: its models asked for, choosing nothing; until they come, no model
    // row, and pressing where Sonnet was chooses nothing.
    click_settings(&mut rt, "settings-tool-opencode");
    assert_eq!(loads.borrow().as_slice(), ["opencode"]);
    assert!(queried.borrow().is_empty(), "nothing asked as a choice");
    assert!(rt.state.chooser().models.is_none(), "loading");
    assert!(!rt.elements().iter().any(|e| e.key.as_deref().is_some_and(|k| k.starts_with("settings-model-"))));
    rt.pointer_down(sonnet[0] + 20.0, sonnet[1] + sonnet[3] / 2.0);
    rt.pointer_up(sonnet[0] + 20.0, sonnet[1] + sonnet[3] / 2.0);
    rt.frame(1.0 / 60.0);
    assert!(picked.borrow().is_empty(), "nothing chosen: {:?}", picked.borrow());
    assert_eq!(rt.state.model.as_deref(), Some("opus"));

    // Back to Claude Code: its models at once, kept from before.
    click_settings(&mut rt, "settings-tool-claude");
    assert!(!rt.state.models_loading);
    assert!(rt.find(&sonnet_key).is_some());
    std::fs::remove_dir_all(&cfg).unwrap();
}

#[test]
fn esc_in_the_drafters_panel_sends_nothing() {
    let (mut rt, sent) = with_menu(NEW, 1, json!({ "words": "a tide clock", "drafter": "opus, low" }));
    click(&mut rt, "chip-0-0");
    offer(&mut rt, &sent, "claude", &["opus"], &["low"]);
    assert_eq!(top(&rt).as_deref(), Some("drafter"), "the chip opens it");
    press(&mut rt, Key::Escape);
    assert_eq!(top(&rt).as_deref(), Some("draft"));
    let after: Vec<Value> = std::iter::from_fn(|| sent.try_recv().ok()).collect();
    assert!(after.is_empty(), "{after:?}");
}

#[test]
fn a_tool_that_is_not_installed_cannot_be_chosen() {
    let (mut rt, sent) = with_menu(NEW, 1, json!({ "words": "a tide clock", "drafter": "opus, low" }));
    press(&mut rt, Key::Right);
    offer(&mut rt, &sent, "claude", &["opus", "sonnet"], &["low"]);
    press(&mut rt, Key::Left);
    let c = chooser_of(&rt).unwrap();
    assert_eq!((c.nav.zone, c.nav.tool_at), (rubric_app::chooser::Zone::Tools, 0));
    press(&mut rt, Key::Down);
    assert_eq!(chooser_of(&rt).unwrap().nav.tool_at, 0, "the keys pass over it");
    click(&mut rt, "drafter-tool-opencode");
    let after: Vec<Value> = std::iter::from_fn(|| sent.try_recv().ok()).collect();
    assert!(after.is_empty(), "{after:?}");
    assert!(rt.state.choice.is_none());
    assert_eq!(top(&rt).as_deref(), Some("drafter"));
}

#[test]
fn the_status_lines_key_acts_without_the_menu() {
    let (mut rt, sent) = on_line(NEW, 1);
    diagnostics(&mut rt, json!([{ "source": "rubric", "code": "drafting", "range": { "start": { "line": 1, "character": 0 } }, "data": { "started": 0 } }]));
    assert!(rt.find("status-action").is_some());
    cmd(&mut rt, Key::Command('.'));
    assert_eq!(drafts(&sent)[0]["params"]["action"], "stop");
    assert_eq!(rt.state.edit.text, NEW);
    diagnostics(&mut rt, ready(1));
    cmd(&mut rt, Key::Command('.'));
    assert!(drafts(&sent).is_empty(), "only the action shown has its key");
}

// The line's status.

fn diagnostics(rt: &mut Runtime<State>, list: Value) {
    let uri = rt.state.uri.clone();
    tell(rt, Incoming::Notification { method: "textDocument/publishDiagnostics".into(), params: json!({ "uri": uri, "diagnostics": list }) });
}

fn ready(line: u32) -> Value {
    json!([{ "source": "rubric", "code": "draft-ready", "range": { "start": { "line": line, "character": 0 } }, "data": { "name": "tide-clock" } }])
}

#[test]
fn the_status_shows_only_while_the_caret_is_on_a_new_line() {
    let (mut rt, _sent) = on_line(NEW, 1);
    rt.frame(1.0 / 60.0);
    assert!(rt.find("status-words").is_some());
    let before = rubric_app::draft::line(&rt.state).unwrap();
    diagnostics(&mut rt, ready(1));
    let after = rubric_app::draft::line(&rt.state).unwrap();
    assert_ne!(before.label, after.label, "the server's word for the line changes what is said");
    assert_eq!(after.tone, rubric_app::draft::Tone::Accent);
    caret_to(&mut rt, 0);
    assert!(rt.find("status-words").is_none());
}

#[test]
fn the_status_follows_a_variant_drafting_on_a_parts_line_with_its_one_action() {
    let text = "before\n::: quote : torn edge\nWords.\n:::";
    let (mut rt, sent) = on_line(text, 1);
    assert!(rubric_app::draft::line(&rt.state).is_none(), "a part with nothing drafting says nothing");
    let note = |code: &str| json!([{ "source": "rubric", "code": code, "range": { "start": { "line": 1, "character": 0 } },
        "data": { "name": "quote-torn-edge", "of": "quote", "variant": true, "started": 0, "message": "no part" } }]);
    diagnostics(&mut rt, note("drafting"));
    let said = rubric_app::draft::line(&rt.state).expect("said");
    assert!(said.label.starts_with("Drafting"));
    assert!(said.fact.is_empty(), "the bar does not repeat the line while drafting");
    cmd(&mut rt, Key::Command('.'));
    let stop = drafts(&sent);
    assert_eq!((stop[0]["params"]["action"].as_str(), stop[0]["params"]["line"].as_u64()), (Some("stop"), Some(1)));
    diagnostics(&mut rt, note("draft-ready"));
    let ready = rubric_app::draft::line(&rt.state).unwrap();
    assert_eq!(ready.label, "Ready");
    assert!(ready.fact.is_empty(), "the bar does not repeat the part or its change: {ready:?}");
    cmd(&mut rt, Key::Enter);
    assert_eq!(drafts(&sent)[0]["params"]["action"], "keep");
    diagnostics(&mut rt, note("draft-failed"));
    let failed = rubric_app::draft::line(&rt.state).unwrap();
    assert_eq!(failed.tone, rubric_app::draft::Tone::Warn);
    assert!(!failed.label.contains("Quote") && !failed.fact.contains("torn"), "only the reason: {failed:?}");
    cmd(&mut rt, Key::Command('r'));
    assert_eq!(drafts(&sent)[0]["params"]["action"], "reroll");
}

#[test]
fn a_draft_finished_on_another_line_is_said_for_a_while() {
    let (mut rt, _sent) = on_line(NEW, 0);
    let drafted = json!({ "status": "ready", "name": "tide-clock", "words": "a tide clock" });
    tell(&mut rt, Incoming::Notification { method: "rubric/drafted".into(), params: drafted.clone() });
    let (said, until) = rt.state.flash.clone().expect("said");
    assert!(said.fact.contains("Tide clock"));
    assert!(said.actions.is_empty(), "nothing to press");
    // It goes once its time has passed.
    rt.state.flash.as_mut().unwrap().1 = 0;
    rubric_app::draft::tick(&mut rt.state);
    assert!(rt.state.flash.is_none() && until > 0);

    // On the line itself, its own status says it.
    let (mut rt, _sent) = on_line(NEW, 1);
    tell(&mut rt, Incoming::Notification { method: "rubric/drafted".into(), params: drafted });
    assert!(rt.state.flash.is_none());
}

#[test]
fn diagnostics_reach_a_post_whose_path_the_server_escapes_differently() {
    let mut s = State::open(PathBuf::from("/home/a/My Site (2)/it's+me.md"), NEW.to_string());
    let (client, _sent) = rubric_app::lsp::Client::recording();
    rubric_app::state::connected(&mut s, client);
    // As Node's pathToFileURL writes it: the space escaped, the rest not.
    let params = json!({ "uri": "file:///home/a/My%20Site%20(2)/it's+me.md", "diagnostics": ready(1) });
    rubric_app::state::incoming(&mut s, Incoming::Notification { method: "textDocument/publishDiagnostics".into(), params });
    assert_eq!(s.drafts.len(), 1);
}

#[test]
fn diagnostics_for_another_document_change_nothing() {
    let (mut rt, _sent) = on_line(NEW, 1);
    tell(&mut rt, Incoming::Notification { method: "textDocument/publishDiagnostics".into(), params: json!({ "uri": "file:///other.md", "diagnostics": ready(1) }) });
    assert!(rt.state.drafts.is_empty());
}

// The look.

fn text_of(rt: &Runtime<State>, key: &str) -> Option<String> {
    rt.elements().into_iter().find(|e| e.key.as_deref() == Some(key)).and_then(|e| e.text)
}

#[test]
fn the_title_row_tracks_saved_and_edited_states() {
    let dir = std::env::temp_dir().join(format!("rubric-app-title-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("walk.md");
    std::fs::write(&path, "---\ntitle: The long walk\n---\n\nbody").unwrap();
    let mut s = State::open(path.clone(), "---\ntitle: The long walk\n---\n\nbody".into());
    s.edit.set_caret(4);
    s.width = 1000.0;
    let mut rt = Runtime::with_text(s, rubric_app::view, (1000.0, 700.0), Env::new(false, 1.0), rubric_app::fonts::text_system());
    rt.frame(0.0);
    assert_eq!(text_of(&rt, "title").as_deref(), Some("The long walk"));
    assert_eq!(rubric_app::state::save_state(&rt.state), rubric_app::state::SaveState::Saved);
    assert!(rt.find("saved").is_none(), "saved shows nothing");
    rt.ime(Ime::Commit("x".into()));
    rt.frame(1.0 / 60.0);
    assert_eq!(rubric_app::state::save_state(&rt.state), rubric_app::state::SaveState::Edited);
    assert!(rt.find("saved").is_some(), "edited shows its mark");
    assert_eq!(text_of(&rt, "saved"), None, "edited is a dot, not words");
    rt.key(KeyEvent { key: Key::Command('s'), mods: Mods { cmd: true, ..Mods::default() } });
    rt.frame(1.0 / 60.0);
    assert_eq!(rubric_app::state::save_state(&rt.state), rubric_app::state::SaveState::Saved);
    assert!(rt.find("saved").is_none(), "written again, the mark goes");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "---\ntitle: The long walk\n---\n\nbodyx");
    std::fs::remove_dir_all(&dir).unwrap();
}

// The panel, and the list of app themes in it.

use rubric_app::panel::{Item, Panel, Row};
use rubric_app::theme::{Look, Mode};

fn fill_of(rt: &Runtime<State>, key: &str) -> rune::Color {
    rt.elements().into_iter().find(|e| e.key.as_deref() == Some(key)).unwrap_or_else(|| panic!("no {key}")).fill
}

fn config(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("rubric-app-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn themed(dir: &std::path::Path) -> Runtime<State> {
    let mut rt = runtime("# Hi\n\nbody", 4);
    let look = Look::load(Some(dir.to_path_buf()), None, None);
    rt.update(|s, _| rubric_app::state::set_look(s, look));
    rt.frame(1.0 / 60.0);
    rt
}

fn cmd(rt: &mut Runtime<State>, key: Key) {
    rt.key(KeyEvent { key, mods: Mods { cmd: true, ..Mods::default() } });
    rt.frame(1.0 / 60.0);
}

#[test]
fn moving_in_the_theme_list_draws_the_app_in_that_theme_and_esc_goes_back() {
    let dir = config("themes-esc");
    let mut rt = themed(&dir);
    let paper = fill_of(&rt, "writing-pane");
    cmd(&mut rt, Key::Command('t'));
    assert_eq!(rt.state.panels.len(), 1);
    assert!(rt.find("panel-0").is_some(), "the list is drawn");
    // Ink, which has no light, is passed over.
    press(&mut rt, Key::Down);
    assert_eq!(rt.state.look.name, "sepia");
    let sepia = fill_of(&rt, "writing-pane");
    assert_ne!(sepia, paper);
    assert_eq!(sepia, Look::load(None, Some("sepia".into()), None).palette.pane);
    press(&mut rt, Key::Escape);
    assert!(rt.state.panels.is_empty());
    assert_eq!(fill_of(&rt, "writing-pane"), paper);
    assert!(!dir.join("app.json").exists(), "nothing written");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn return_in_the_theme_list_keeps_the_theme_for_the_next_start() {
    let dir = config("themes-keep");
    let mut rt = themed(&dir);
    cmd(&mut rt, Key::Command('t'));
    press(&mut rt, Key::Down);
    press(&mut rt, Key::Enter);
    assert!(rt.state.panels.is_empty());
    assert_eq!(rt.state.look.name, "sepia");
    assert_eq!(Look::load(Some(dir.clone()), None, None).name, "sepia", "a new start reads it");
    assert_eq!(rt.state.edit.text, "# Hi\n\nbody", "Return went to the list");
    std::fs::remove_dir_all(&dir).unwrap();
}

fn off(rt: &Runtime<State>, id: &str) -> bool {
    rt.state.panels[0].rows.iter().any(|r| matches!(r, Row::Item(i) if i.id == id && i.off))
}

#[test]
fn a_theme_with_one_mode_is_dimmed_in_the_other_and_passed_over() {
    let dir = config("themes-modes");
    let mut rt = themed(&dir);
    cmd(&mut rt, Key::Command('t'));
    assert!(!off(&rt, "paper") && off(&rt, "ink"), "light: the dark-only themes are dimmed");
    // Up from Paper to Mode, then Right: dark.
    press(&mut rt, Key::Up);
    assert_eq!(rt.state.panels[0].active_id(), Some("mode"));
    let paper = fill_of(&rt, "writing-pane");
    press(&mut rt, Key::Right);
    assert_eq!(rt.state.look.mode, Mode::Dark);
    assert!(off(&rt, "paper") && off(&rt, "sepia") && !off(&rt, "ink") && !off(&rt, "fjord"));
    assert_eq!(rt.state.look.name, "paper", "the theme drawn stays");
    assert_eq!(fill_of(&rt, "writing-pane"), paper);
    // Down passes over Paper and Sepia.
    press(&mut rt, Key::Down);
    assert_eq!(rt.state.panels[0].active_id(), Some("ink"));
    press(&mut rt, Key::Down);
    assert_eq!(rt.state.panels[0].active_id(), Some("fjord"));
    // A press on a dimmed row does nothing.
    click(&mut rt, "row-themes-sepia");
    assert_eq!((rt.state.look.name.as_str(), rt.state.panels.len()), ("fjord", 1));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_writers_own_theme_is_noted_custom() {
    let dir = config("themes-custom");
    std::fs::create_dir_all(dir.join("themes")).unwrap();
    std::fs::write(dir.join("themes/mine.json"), r##"{ "theme": { "background": "#ffffff", "text": "#111111" } }"##).unwrap();
    let mut rt = themed(&dir);
    cmd(&mut rt, Key::Command('t'));
    let note = rt.state.panels[0].rows.iter().find_map(|r| match r {
        Row::Item(i) if i.id == "mine" => i.note.clone(),
        _ => None,
    });
    assert_eq!(note.as_deref(), Some(rubric_app::draft::CUSTOM));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_theme_list_wraps() {
    let dir = config("themes-wrap");
    let mut rt = themed(&dir);
    cmd(&mut rt, Key::Command('t'));
    press(&mut rt, Key::Up);
    press(&mut rt, Key::Up);
    let last = rt.state.look.themes.iter().rev().find(|e| e.has(Mode::Light)).unwrap().name.clone();
    assert_eq!(rt.state.panels[0].active_id(), Some(last.as_str()), "Up on the first row goes to the last");
    press(&mut rt, Key::Down);
    assert_eq!(rt.state.panels[0].active_id(), Some("mode"), "Down on the last goes to the first");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_typed_letter_closes_the_theme_list_restores_the_theme_and_lands_in_the_text() {
    let dir = config("themes-type");
    let mut rt = themed(&dir);
    cmd(&mut rt, Key::Command('t'));
    press(&mut rt, Key::Down);
    rt.ime(Ime::Commit("x".into()));
    rt.frame(1.0 / 60.0);
    assert!(rt.state.panels.is_empty());
    assert_eq!(rt.state.look.name, "paper");
    assert_eq!(rt.state.edit.text, "# Hix\n\nbody");
    std::fs::remove_dir_all(&dir).unwrap();
}

fn controls() -> Panel {
    Panel::new("test", "Test", 260.0, vec![
        Row::Field { id: "words".into(), label: None, placeholder: "words".into(), value: String::new(), prompt: false },
        Row::Seg { id: "size".into(), label: "Size".into(), choices: vec!["Normal".into(), "Large".into(), "Huge".into()], on: 0 },
        Row::Item(Item::new("keep", "Keep")),
    ])
}

#[test]
fn a_press_on_a_segment_sets_that_segment() {
    let mut rt = runtime("text", 4);
    rt.update(|s, _| s.panels = vec![controls()]);
    for _ in 0..20 {
        rt.frame(1.0 / 60.0);
    }
    let (x, y) = rt.find("row-test-size-2").expect("the segment is drawn");
    rt.pointer_move(x, y);
    rt.frame(1.0 / 60.0);
    rt.pointer_down(x, y);
    rt.frame(1.0 / 60.0);
    rt.pointer_up(x, y);
    rt.frame(1.0 / 60.0);
    assert!(matches!(rt.state.panels[0].rows[1], Row::Seg { on: 2, .. }), "{:?}", rt.state.panels[0].rows[1]);
}

#[test]
fn typing_in_a_panels_field_leaves_the_writing_alone() {
    let mut rt = runtime("text", 4);
    rt.update(|s, tx| {
        s.panels = vec![controls()];
        tx.focus("panel-field", false);
    });
    rt.frame(1.0 / 60.0);
    rt.ime(Ime::Commit("torn".into()));
    rt.frame(1.0 / 60.0);
    press(&mut rt, Key::Backspace);
    assert_eq!(rt.state.field.text, "tor");
    assert_eq!(rt.state.edit.text, "text");
    assert_eq!(rt.state.version, 1);
    press(&mut rt, Key::Down);
    assert_eq!(rt.state.panels[0].active_id(), Some("size"));
    assert!(editor_focused(&rt), "off the field, the editor has the keys again");
    press(&mut rt, Key::Escape);
    assert!(rt.state.panels.is_empty());
}

#[test]
fn panels_are_drawn_inside_the_writing_pane() {
    let mut rt = runtime("text", 4);
    let mut second = controls();
    second.id = "second".into();
    second.from = Some(2);
    rt.update(|s, _| {
        s.split = 0.9;
        s.panels = vec![controls(), second];
    });
    for _ in 0..20 {
        rt.frame(1.0 / 60.0);
    }
    let pane = rt.state.pane;
    for key in ["panel-0", "panel-1"] {
        let r = rt.elements().into_iter().find(|e| e.key.as_deref() == Some(key)).unwrap_or_else(|| panic!("no {key}")).rect;
        assert!(r[0] >= pane[0] && r[0] + r[2] <= pane[0] + pane[2] && r[1] >= pane[1] && r[1] + r[3] <= pane[1] + pane[3], "{key} {r:?} in {pane:?}");
    }
}

#[test]
fn in_a_narrow_pane_the_second_panel_replaces_the_first_and_its_back_row_goes_back() {
    let mut rt = runtime("text", 4);
    let mut second = controls();
    second.id = "second".into();
    second.from = Some(2);
    rt.update(|s, _| s.panels = vec![controls(), second]);
    for _ in 0..20 {
        rt.frame(1.0 / 60.0);
    }
    assert!(rt.find("panel-0").is_none() && rt.find("panel-1").is_some());
    let (x, y) = rt.find("panel-back").expect("a row back");
    rt.pointer_move(x, y);
    rt.frame(1.0 / 60.0);
    rt.pointer_down(x, y);
    rt.frame(1.0 / 60.0);
    rt.pointer_up(x, y);
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.panels.len(), 1);
    assert_eq!(rt.state.panels[0].id, "test");
}

#[test]
fn a_still_pointer_under_the_theme_list_chooses_nothing() {
    let dir = config("themes-still");
    let mut rt = themed(&dir);
    cmd(&mut rt, Key::Command('t'));
    for _ in 0..20 {
        rt.frame(1.0 / 60.0);
    }
    let (x, y) = rt.find(&rubric_app::look::row_key("themes", "aura")).expect("drawn");
    press(&mut rt, Key::Escape);
    rt.pointer_move(x, y);
    rt.frame(1.0 / 60.0);
    cmd(&mut rt, Key::Command('t'));
    for _ in 0..20 {
        rt.frame(1.0 / 60.0);
    }
    assert_eq!(rt.state.look.name, "paper", "opened under a resting pointer");
    assert_eq!(rt.state.panels[0].active_id(), Some("paper"));
    // Up past the first row wraps to the last, scrolling the list under the pointer.
    for _ in 0..2 {
        press(&mut rt, Key::Up);
        rt.frame(1.0 / 60.0);
    }
    for _ in 0..20 {
        rt.frame(1.0 / 60.0);
    }
    let last = rt.state.look.themes.iter().rev().find(|e| e.has(Mode::Light)).unwrap().name.clone();
    assert_eq!(rt.state.panels[0].active_id(), Some(last.as_str()), "scrolled past a resting pointer");
    assert_eq!(rt.state.look.name, last);
    // The pointer moving onto a row does take it.
    let near = rt.state.look.themes.iter().rev().filter(|e| e.has(Mode::Light)).nth(1).unwrap().name.clone();
    let (x, y) = rt.find(&rubric_app::look::row_key("themes", &near)).expect("drawn");
    rt.pointer_move(x, y);
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.look.name, near);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_mode_in_the_theme_list_redraws_at_once_is_kept_with_return_and_restored_by_esc() {
    let dir = config("themes-mode");
    let mut rt = themed(&dir);
    let light = fill_of(&rt, "writing-pane");
    cmd(&mut rt, Key::Command('t'));
    press(&mut rt, Key::Up);
    assert_eq!(rt.state.panels[0].active_id(), Some(rubric_app::look::MODE), "the mode is the list's first row");
    press(&mut rt, Key::Right);
    assert_eq!(rt.state.look.mode, Mode::Dark);
    assert_eq!(fill_of(&rt, "writing-pane"), Look::load(None, Some("paper".into()), Some(Mode::Dark)).palette.pane);
    press(&mut rt, Key::Escape);
    assert_eq!((rt.state.look.name.as_str(), rt.state.look.mode), ("paper", Mode::Light));
    assert_eq!(fill_of(&rt, "writing-pane"), light);
    assert!(!dir.join("app.json").exists(), "nothing written");

    cmd(&mut rt, Key::Command('t'));
    press(&mut rt, Key::Up);
    press(&mut rt, Key::Right);
    press(&mut rt, Key::Down);
    assert_eq!((rt.state.look.name.as_str(), rt.state.look.mode), ("ink", Mode::Dark));
    press(&mut rt, Key::Enter);
    let next = Look::load(Some(dir.clone()), None, None);
    assert_eq!((next.name.as_str(), next.mode), ("ink", Mode::Dark), "a new start reads both");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_key_that_opens_the_theme_list_closes_it() {
    let dir = config("themes-toggle");
    let mut rt = themed(&dir);
    cmd(&mut rt, Key::Command('t'));
    press(&mut rt, Key::Down);
    cmd(&mut rt, Key::Command('t'));
    assert!(rt.state.panels.is_empty());
    assert_eq!(rt.state.look.name, "paper", "the theme before comes back");
    std::fs::remove_dir_all(&dir).unwrap();
}

// A placed part's menu (task 5).

fn sent_to(sent: &std::sync::mpsc::Receiver<Value>, method: &str) -> Vec<Value> {
    std::iter::from_fn(|| sent.try_recv().ok()).filter(|m| m["method"] == method).collect()
}

const QUOTE: &str = "before\n::: quote\nWords inside.\n:::\nafter";

fn quote(kind: &str) -> Value {
    json!({ "name": "quote", "kind": kind, "uses": { "blocks": 3, "pages": 2 }, "close": 3,
        "settings": [
            { "name": "size", "type": "choice", "values": ["normal", "large"], "default": "normal" },
            { "name": "cite", "type": "text" } ],
        "look": [ { "name": "shadow", "type": "choice", "values": ["none", "soft", "deep"], "default": "none" } ] })
}

/// Tab on the part's line, the server's part and its drafts answered: its menu is open.
fn part_menu(text: &str, line: u32, part: Value, view: Value) -> (Runtime<State>, std::sync::mpsc::Receiver<Value>) {
    let (mut rt, sent) = on_line(text, line);
    press(&mut rt, Key::Tab);
    let all: Vec<Value> = std::iter::from_fn(|| sent.try_recv().ok()).collect();
    let asked = all.iter().find(|m| m["method"] == "rubric/part").expect("Tab asks what the part is");
    let look = all.iter().find(|m| m["method"] == "rubric/draft").expect("and its drafts together");
    answer(&mut rt, asked, part);
    answer(&mut rt, look, view);
    assert_eq!(top(&rt).as_deref(), Some("part"));
    (rt, sent)
}

#[test]
fn a_part_menu_segment_sends_set_with_its_name_and_value_and_nothing_else() {
    let (mut rt, sent) = part_menu(QUOTE, 1, quote("catalog"), json!({ "words": "A quote", "of": "quote", "catalog": true }));
    assert_eq!(rows(&rt)[0], "set:size");
    press(&mut rt, Key::Right);
    let all: Vec<Value> = std::iter::from_fn(|| sent.try_recv().ok()).collect();
    assert_eq!(all.len(), 1, "{all:?}");
    assert_eq!(all[0]["method"], "rubric/part");
    assert_eq!(all[0]["params"]["set"], json!({ "name": "size", "value": "large" }));
    assert_eq!(all[0]["params"]["line"], 1);
    // The server's line goes in place, and the menu stays.
    answer(&mut rt, &all[0], json!({ "replace": "::: quote size=large" }));
    assert_eq!(rt.state.edit.text, "before\n::: quote size=large\nWords inside.\n:::\nafter");
    assert_eq!(top(&rt).as_deref(), Some("part"));
    let change = sent_to(&sent, "textDocument/didChange");
    assert_eq!(change.len(), 1, "the server hears of it");
    // A second change goes from the line as it reads now.
    press(&mut rt, Key::Left);
    let next = sent_to(&sent, "rubric/part");
    assert_eq!(next[0]["params"]["set"]["value"], "normal");
}

#[test]
fn a_cramped_choice_opens_its_values_and_sets_the_one_chosen() {
    let storm = || json!({ "name": "quote", "kind": "catalog", "close": 3,
        "settings": [ { "name": "variant", "type": "choice", "values": ["plain", "blueprint", "storm", "thunderhead"], "default": "plain" } ] });
    for by in ["keys", "pointer"] {
        let (mut rt, sent) = part_menu(QUOTE, 1, storm(), json!({ "words": "A quote", "of": "quote", "catalog": true }));
        let row = rt.state.panels[0].rows.iter().find(|r| r.id() == Some("set:variant")).expect("the variant's row").clone();
        assert!(matches!(&row, Row::Item(i) if i.more), "{by}: a row that opens its values, not segments: {row:?}");
        if by == "keys" {
            press(&mut rt, Key::Enter);
        } else {
            click(&mut rt, "row-part-set:variant");
        }
        assert_eq!(top(&rt).as_deref(), Some("part-choices"), "{by}");
        assert_eq!(rows(&rt), ["plain", "blueprint", "storm", "thunderhead"], "{by}");
        if by == "keys" {
            press(&mut rt, Key::Down);
            press(&mut rt, Key::Down);
            press(&mut rt, Key::Enter);
        } else {
            click(&mut rt, "row-part-choices-storm");
        }
        let set = sent_to(&sent, "rubric/part");
        assert_eq!(set.last().expect("a set")["params"]["set"], json!({ "name": "variant", "value": "storm" }), "{by}");
        assert_eq!(top(&rt).as_deref(), Some("part"), "{by}: the values close, the menu stays");
    }
}

#[test]
fn crossing_every_row_of_a_parts_menu_moves_no_focus() {
    let (mut rt, _sent) = part_menu(QUOTE, 1, quote("catalog"), json!({ "words": "A quote", "of": "quote", "catalog": true }));
    let n = rt.state.panels[0].rows.iter().filter(|r| r.takes_focus()).count();
    let shift_tab = KeyEvent { key: Key::Tab, mods: Mods { shift: true, ..Mods::default() } };
    let mut seen = std::collections::HashSet::new();
    for round in 0..6 {
        for _ in 0..n + 1 {
            if round % 2 == 0 { press(&mut rt, Key::Down) } else { press(&mut rt, Key::Tab) }
            seen.insert(rt.state.panels[0].active_id().unwrap().to_string());
            assert!(editor_focused(&rt) && !field_focused(&rt), "on {:?}", rt.state.panels[0].active_id());
        }
        for _ in 0..n + 1 {
            if round % 2 == 0 { press(&mut rt, Key::Up) } else { rt.key(shift_tab.clone()); rt.frame(1.0 / 60.0); }
            assert!(editor_focused(&rt) && !field_focused(&rt), "on {:?}", rt.state.panels[0].active_id());
        }
    }
    assert!(seen.contains("set:cite") && seen.contains("words"), "both fields were crossed: {seen:?}");
    assert_eq!(top(&rt).as_deref(), Some("part"), "Tab chose nothing");
    assert_eq!(rt.state.edit.text, QUOTE);
}

#[test]
fn typing_on_a_field_row_keeps_the_first_character_as_a_key_or_a_commit() {
    for first in ["key", "commit"] {
        let (mut rt, sent) = part_menu(QUOTE, 1, quote("catalog"), json!({ "words": "A quote", "of": "quote", "catalog": true }));
        press(&mut rt, Key::Down);
        assert_eq!(rt.state.panels[0].active_id(), Some("set:cite"));
        if first == "key" { press(&mut rt, Key::Text("A".into())) } else { rt.ime(Ime::Commit("A".into())); rt.frame(1.0 / 60.0); }
        assert!(field_focused(&rt), "{first}: typed on, the field has the keys");
        rt.ime(Ime::Commit(". Keeper".into()));
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.edit.text, QUOTE, "{first}: the writing is untouched");
        press(&mut rt, Key::Enter);
        let set = sent_to(&sent, "rubric/part");
        assert_eq!(set[0]["params"]["set"], json!({ "name": "cite", "value": "A. Keeper" }), "{first}");
        assert!(editor_focused(&rt), "{first}: Return gives the keys back to the writing");
        // The writing's history is as it was: undo brings back no stray text.
        press(&mut rt, Key::Escape);
        cmd(&mut rt, Key::Command('z'));
        assert_eq!(rt.state.edit.text, QUOTE, "{first}");
    }
}

/// The tip that shows (`tip.rs`): its words and keys, and where it is drawn.
fn shown_tip(rt: &Runtime<State>) -> Option<(String, [f32; 4])> {
    let (_, t) = rt.state.tips.over.as_ref()?;
    let r = rt.elements().into_iter().find(|e| e.key.as_deref() == Some("tip") && !e.exiting)?.rect;
    Some((t.text(), r))
}

fn rect_of(rt: &Runtime<State>, key: &str) -> [f32; 4] {
    rt.elements().into_iter().find(|e| e.key.as_deref() == Some(key) && !e.exiting).unwrap_or_else(|| panic!("no {key}")).rect
}

#[test]
fn a_panel_hangs_from_the_start_of_its_line_and_stays_there_until_the_writing_scrolls() {
    let text = format!("{}::: quote\nWords inside.\n:::\n{}", "Line before.\n\n".repeat(8), "Line after.\n\n".repeat(40));
    let at = 16;
    let (mut rt, sent) = part_menu(&text, at, quote("catalog"), json!({ "words": "A quote", "of": "quote", "catalog": true }));
    settle(&mut rt);
    let first = rect_of(&rt, "panel-0");
    let editor = rect_of(&rt, "editor");
    assert!((first[0] - editor[0]).abs() < 1.0, "at the line's left edge: {first:?} {editor:?}");
    // A setting written puts the caret at the end of a longer line: the panel stays.
    press(&mut rt, Key::Right);
    let set = sent_to(&sent, "rubric/part");
    answer(&mut rt, &set[0], json!({ "replace": "::: quote size=large cite=\"The keeper of the lighthouse\"" }));
    settle(&mut rt);
    assert_eq!(top(&rt).as_deref(), Some("part"));
    assert_eq!(rect_of(&rt, "panel-0")[..2], first[..2], "the panel did not move");
    // The writing scrolls: the panel goes with its line.
    let pane = rect_of(&rt, "writing");
    rt.wheel(pane[0] + 4.0, pane[1] + pane[3] - 10.0, -60.0);
    settle(&mut rt);
    let moved = rect_of(&rt, "editor")[1] - editor[1];
    assert!(moved < -1.0, "the writing scrolled: {moved}");
    let now = rect_of(&rt, "panel-0");
    assert!((now[1] - (first[1] + moved)).abs() < 1.0, "the panel followed: {now:?} from {first:?} by {moved}");
}

#[test]
fn the_time_to_a_menu_names_the_menu_and_the_servers_share_once() {
    let (rt, _sent) = part_menu(QUOTE, 1, quote("catalog"), json!({ "words": "A quote", "of": "quote", "catalog": true }));
    let said = rubric_app::state::menu_drawn(&rt.state).expect("said");
    assert!(said.contains(": part,") && said.contains("server"), "{said}");
    assert!(rubric_app::state::menu_drawn(&rt.state).is_none(), "once");
    let (rt, _sent) = with_menu(NEW, 1, json!({ "words": "a tide clock" }));
    assert!(rubric_app::state::menu_drawn(&rt.state).unwrap().contains(": draft,"));
}

#[test]
fn undo_after_a_setting_restores_the_line() {
    let (mut rt, sent) = part_menu(QUOTE, 1, quote("catalog"), json!({ "words": "A quote", "of": "quote", "catalog": true }));
    press(&mut rt, Key::Right);
    let set = sent_to(&sent, "rubric/part");
    answer(&mut rt, &set[0], json!({ "replace": "::: quote size=large" }));
    cmd(&mut rt, Key::Command('z'));
    assert_eq!(rt.state.edit.text, QUOTE);
    assert!(rt.state.panels.is_empty(), "undo is the writing's: the menu closes");
}

#[test]
fn a_text_setting_is_typed_in_its_field_and_sent_on_return() {
    let (mut rt, sent) = part_menu(QUOTE, 1, quote("catalog"), json!({ "words": "A quote", "of": "quote", "catalog": true }));
    press(&mut rt, Key::Down);
    assert_eq!(rt.state.panels[0].active_id(), Some("set:cite"));
    rt.ime(Ime::Commit("A. Keeper".into()));
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.edit.text, QUOTE, "typed in the field, not the writing");
    press(&mut rt, Key::Enter);
    let set = sent_to(&sent, "rubric/part");
    assert_eq!(set[0]["params"]["set"], json!({ "name": "cite", "value": "A. Keeper" }));
}

#[test]
fn remove_on_a_catalog_part_keeps_the_blocks_writing() {
    let (mut rt, sent) = part_menu(QUOTE, 1, quote("catalog"), json!({ "words": "A quote", "of": "quote", "catalog": true }));
    let del = if cfg!(target_os = "macos") { Key::Backspace } else { Key::Delete };
    cmd(&mut rt, del);
    assert_eq!(rt.state.edit.text, "before\nWords inside.\nafter");
    assert!(drafts(&sent).is_empty(), "the server is asked nothing");
    cmd(&mut rt, Key::Command('z'));
    assert_eq!(rt.state.edit.text, QUOTE, "one undo");
}

#[test]
fn remove_on_an_own_part_sends_nothing_until_the_second_panels_choice() {
    let tide = "::: tide-table\n:::";
    let own = json!({ "name": "tide-table", "kind": "own", "uses": { "blocks": 3, "pages": 2 }, "close": 1, "settings": [], "look": [] });
    let (mut rt, sent) = part_menu(tide, 0, own, json!({ "words": "Tides", "of": "tide-table" }));
    let del = if cfg!(target_os = "macos") { Key::Backspace } else { Key::Delete };
    cmd(&mut rt, del.clone());
    assert_eq!(top(&rt).as_deref(), Some("remove"));
    assert!(std::iter::from_fn(|| sent.try_recv().ok()).next().is_none(), "nothing sent yet");
    assert_eq!(rows(&rt), ["keep", "unwrap", "remove-site"]);
    press(&mut rt, Key::Enter);
    assert_eq!(top(&rt).as_deref(), Some("part"), "Keep goes back");
    assert!(std::iter::from_fn(|| sent.try_recv().ok()).next().is_none());
    cmd(&mut rt, del);
    rt.update(|s, _| { s.panels[1].focus("remove-site"); });
    press(&mut rt, Key::Enter);
    let removed = drafts(&sent);
    assert_eq!(removed.len(), 1);
    assert_eq!(removed[0]["params"]["action"], "remove");
}

#[test]
fn reroll_with_changes_on_a_kept_part_rerolls_it_in_place_with_the_notes() {
    let tide = "::: tide-table\n:::";
    let own = json!({ "name": "tide-table", "kind": "own", "uses": { "blocks": 1, "pages": 1 }, "close": 1, "settings": [], "look": [] });
    let (mut rt, sent) = part_menu(tide, 0, own, json!({ "words": "Tides", "of": "tide-table" }));
    rt.update(|s, _| { s.panels[0].focus("notes"); });
    press(&mut rt, Key::Enter);
    rt.frame(1.0 / 60.0);
    assert_eq!(top(&rt).as_deref(), Some("notes"));
    rt.ime(Ime::Commit("rounder corners".into()));
    rt.frame(1.0 / 60.0);
    press(&mut rt, Key::Enter);
    let reroll = drafts(&sent);
    assert_eq!(reroll.len(), 1);
    let p = &reroll[0]["params"];
    assert_eq!((p["action"].as_str(), p["change"].as_str(), p["line"].as_u64()), (Some("reroll"), Some("rounder corners"), Some(0)));
    assert!(p.get("variant").is_none(), "in place, not a new variant");
    assert_eq!(rt.state.edit.text, tide, "the line stays as it was");
    assert!(rt.state.panels.is_empty());
}

#[test]
fn kept_and_removed_are_said_once_the_server_has_done_it() {
    let tide = "::: tide-table\n:::";
    let own = || json!({ "name": "tide-table", "kind": "own", "uses": { "blocks": 1, "pages": 1 }, "close": 1, "settings": [], "look": [] });
    let label = |rt: &Runtime<State>| rt.state.flash.as_ref().map(|f| f.0.label.clone());
    // Add to every site, refused.
    let (mut rt, sent) = part_menu(tide, 0, own(), json!({ "words": "Tides", "of": "tide-table" }));
    rt.update(|s, _| { s.panels[0].focus("global"); });
    press(&mut rt, Key::Enter);
    let keep = drafts(&sent);
    assert_eq!(keep[0]["params"]["global"], true);
    assert_eq!(label(&rt), None, "nothing said before the answer");
    answer(&mut rt, &keep[0], json!({ "error": "no such part" }));
    assert_eq!(label(&rt).as_deref(), Some("Failed"));
    // Remove from site, done.
    let (mut rt, sent) = part_menu(tide, 0, own(), json!({ "words": "Tides", "of": "tide-table" }));
    rt.update(|s, _| { s.panels[0].focus("remove-ask"); });
    press(&mut rt, Key::Enter);
    rt.update(|s, _| { s.panels[1].focus("remove-site"); });
    press(&mut rt, Key::Enter);
    let removed = drafts(&sent);
    assert_eq!(label(&rt), None);
    answer(&mut rt, &removed[0], json!({}));
    assert_eq!(label(&rt).as_deref(), Some("Removed"));
}

#[test]
fn change_writes_the_words_after_the_colon_and_drafts_a_variant() {
    let (mut rt, sent) = part_menu(QUOTE, 1, quote("catalog"), json!({ "words": "A quote", "of": "quote", "catalog": true, "drafter": "opus, low" }));
    rt.update(|s, _| { s.panels[0].focus("change"); });
    press(&mut rt, Key::Enter);
    assert_eq!(top(&rt).as_deref(), Some("change"));
    rt.ime(Ime::Commit("torn edge".into()));
    rt.frame(1.0 / 60.0);
    press(&mut rt, Key::Enter);
    assert_eq!(rt.state.edit.text.lines().nth(1), Some("::: quote : torn edge"));
    let built = drafts(&sent);
    assert_eq!(built.len(), 1);
    assert_eq!((built[0]["params"]["action"].as_str(), built[0]["params"]["variant"].as_bool()), (Some("build"), Some(true)));
    assert!(rt.state.panels.is_empty());
}

// The prompt: what a drafter is asked, in a box that grows with it.

const KITTEN: &str = "a kitten that walks in from outside of the picture, running stopping, yawning, different cat colors, speeds, actions, and the ability to make the picture different sizes";

/// Change… open on the quote, its words typed: the field has the keys.
fn change_typed(words: &str) -> (Runtime<State>, std::sync::mpsc::Receiver<Value>) {
    let (mut rt, sent) = part_menu(QUOTE, 1, quote("catalog"), json!({ "words": "A quote", "of": "quote", "catalog": true, "drafter": "opus, low" }));
    rt.update(|s, _| { s.panels[0].focus("change"); });
    press(&mut rt, Key::Enter);
    assert_eq!(top(&rt).as_deref(), Some("change"));
    rt.ime(Ime::Commit(words.into()));
    for _ in 0..4 {
        rt.frame(1.0 / 60.0);
    }
    (rt, sent)
}

#[test]
fn long_words_in_change_grow_its_box_above_draft_variant_and_go_on_one_line() {
    let (rt, _) = change_typed("torn");
    let short = rect_of(&rt, "panel-prompt-1");
    let (mut rt2, _) = change_typed(KITTEN);
    let grown = rect_of(&rt2, "panel-prompt-1");
    assert!(grown[3] > short[3] + 10.0, "the box grows with the words: {short:?} then {grown:?}");
    assert!(inside(rect_of(&rt2, "panel-field"), grown), "the words stay in their box");
    assert!(inside(grown, rect_of(&rt2, "panel-1")), "the box stays in its panel");
    let variant = rect_of(&rt2, "row-change-variant");
    assert!(grown[1] + grown[3] <= variant[1], "the box ends above Draft variant: {grown:?} {variant:?}");
    // Return drafts, with the words on the line's one line.
    press(&mut rt2, Key::Enter);
    let line = rt2.state.edit.text.lines().nth(1).unwrap().to_string();
    assert!(line.starts_with("::: quote : a kitten") && line.ends_with("different sizes"), "{line}");
    assert_eq!(rt2.state.edit.text.lines().count(), QUOTE.lines().count());
}

#[test]
fn a_prompt_stops_growing_at_its_cap_and_scrolls() {
    let long = std::iter::repeat_n(KITTEN, 4).collect::<Vec<_>>().join(" ");
    let (rt, _) = change_typed(&long);
    let boxed = rect_of(&rt, "panel-prompt-1");
    let cap = rubric_app::panel::prompt_box(&long, rubric_app::panel::PROMPT_WIDTH);
    assert!((boxed[3] - cap).abs() < 0.5, "at the cap: {} != {cap}", boxed[3]);
    let view = rect_of(&rt, "panel-prompt-scroll");
    assert!(rect_of(&rt, "panel-field")[3] > view[3] + 1.0, "the words run past the view, which scrolls");
    assert!(boxed[1] + boxed[3] <= rect_of(&rt, "row-change-variant")[1]);
}

#[test]
fn a_prompt_keeps_its_height_without_the_keys_and_its_keys_stay_in_it() {
    let (mut rt, _) = change_typed(KITTEN);
    let live = rect_of(&rt, "panel-prompt-1");
    // Shift+Return breaks no line and closes nothing; Up and Down stay in the words.
    rt.key(KeyEvent { key: Key::Enter, mods: Mods { shift: true, ..Mods::default() } });
    rt.frame(1.0 / 60.0);
    press(&mut rt, Key::Up);
    press(&mut rt, Key::Down);
    assert_eq!(top(&rt).as_deref(), Some("change"));
    assert_eq!(rt.state.panels[1].active_id(), Some("words"));
    assert_eq!(rt.state.field.text, KITTEN);
    assert!(field_focused(&rt));
    // Tab to Draft variant: the words are drawn as they were, at the same height.
    press(&mut rt, Key::Tab);
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.panels[1].active_id(), Some("variant"));
    assert!(!field_focused(&rt));
    let resting = rect_of(&rt, "panel-prompt-1");
    assert!((resting[3] - live[3]).abs() < 0.5, "{live:?} then {resting:?}");
}

#[test]
fn the_drafters_chooser_goes_back_to_the_prompt_with_its_words() {
    let (mut rt, sent) = change_typed("torn edge");
    while sent.try_recv().is_ok() {}
    rt.update(|s, _| { s.panels[1].focus("variant"); });
    // Esc: back to the words.
    press(&mut rt, Key::Right);
    offer(&mut rt, &sent, "claude", &["opus", "sonnet"], &["low", "medium"]);
    assert_eq!(top(&rt).as_deref(), Some("drafter"));
    press(&mut rt, Key::Escape);
    assert_eq!(top(&rt).as_deref(), Some("change"));
    assert!(matches!(&rt.state.panels[1].rows[0], Row::Field { value, .. } if value == "torn edge"));
    // A model taken: back to the words, and the draft goes with that model.
    rt.update(|s, _| { s.panels[1].focus("variant"); });
    press(&mut rt, Key::Right);
    offer(&mut rt, &sent, "claude", &["opus", "sonnet"], &["low", "medium"]);
    press(&mut rt, Key::Down);
    press(&mut rt, Key::Enter);
    assert_eq!(top(&rt).as_deref(), Some("change"));
    assert!(matches!(&rt.state.panels[1].rows[0], Row::Field { value, .. } if value == "torn edge"));
    while sent.try_recv().is_ok() {}
    rt.update(|s, _| { s.panels[1].focus("variant"); });
    press(&mut rt, Key::Enter);
    let built = drafts(&sent);
    assert_eq!(built.len(), 1);
    assert_eq!(built[0]["params"]["drafter"]["model"].as_str(), Some("sonnet"));
    assert_eq!(rt.state.edit.text.lines().nth(1), Some("::: quote : torn edge"));
}

#[test]
fn reroll_words_grow_their_box_above_reroll_and_the_chooser_goes_back_to_them() {
    let (mut rt, sent) = with_menu(NEW, 1, READY());
    rt.update(|s, _| { s.panels[0].focus("notes"); });
    press(&mut rt, Key::Enter);
    rt.ime(Ime::Commit(KITTEN.into()));
    for _ in 0..4 {
        rt.frame(1.0 / 60.0);
    }
    let boxed = rect_of(&rt, "panel-prompt-1");
    assert!(inside(rect_of(&rt, "panel-field"), boxed));
    assert!(boxed[1] + boxed[3] <= rect_of(&rt, "row-notes-reroll")[1]);
    while sent.try_recv().is_ok() {}
    rt.update(|s, _| { s.panels[1].focus("reroll"); });
    press(&mut rt, Key::Right);
    offer(&mut rt, &sent, "claude", &["opus", "sonnet"], &["low", "medium"]);
    assert_eq!(top(&rt).as_deref(), Some("drafter"));
    press(&mut rt, Key::Escape);
    assert_eq!(top(&rt).as_deref(), Some("notes"));
    rt.update(|s, _| { s.panels[1].focus("reroll"); });
    press(&mut rt, Key::Enter);
    let reroll = drafts(&sent);
    assert_eq!(reroll[0]["params"]["change"].as_str(), Some(KITTEN));
}

#[test]
fn a_field_that_is_no_prompt_stays_one_line_with_long_words() {
    let mut rt = runtime("text", 4);
    rt.update(|s, tx| {
        s.panels = vec![controls()];
        tx.focus("panel-field", false);
    });
    rt.frame(1.0 / 60.0);
    rt.ime(Ime::Commit(KITTEN.into()));
    rt.frame(1.0 / 60.0);
    let line = rubric_app::fonts::ui(400.0).line_px();
    assert!(rect_of(&rt, "panel-field")[3] < 1.5 * line, "one line: {:?}", rect_of(&rt, "panel-field"));
    assert_eq!(rubric_app::panel::row_height(&rt.state.panels[0].rows[0], 260.0), rubric_app::panel::FIELD);
}

// Insert part… and a line of words (task 6).

fn poll(rt: &mut Runtime<State>) {
    rt.poll = Some(rubric_app::insert::poll);
}

/// Tab on the empty line 1, then Insert part…, its list answered with `parts`.
fn insert_list(parts: Value) -> (Runtime<State>, std::sync::mpsc::Receiver<Value>) {
    let (mut rt, sent) = on_line("a\n\nb", 1);
    poll(&mut rt);
    press(&mut rt, Key::Tab);
    assert_eq!(top(&rt).as_deref(), Some("insert-menu"));
    press(&mut rt, Key::Enter);
    assert_eq!(top(&rt).as_deref(), Some("insert"));
    let asked = sent_to(&sent, "rubric/parts");
    assert_eq!(asked.len(), 1);
    assert!(asked[0]["params"].get("words").is_none(), "no words: the whole catalog");
    answer(&mut rt, &asked[0], json!({ "parts": parts }));
    (rt, sent)
}

fn catalog() -> Value {
    json!([{ "name": "steps", "description": "Steps", "group": "Lists and steps" }, { "name": "quote", "description": "A quote", "group": "Writing" },
        { "name": "divider", "description": "A rule", "group": "Writing", "empty": true }])
}

#[test]
fn typing_in_insert_part_asks_once_after_the_pause_and_drops_older_answers() {
    let (mut rt, sent) = insert_list(catalog());
    for ch in ["x", "y", "z"] {
        rt.ime(Ime::Commit(ch.into()));
        rt.frame(0.05);
    }
    assert!(sent_to(&sent, "rubric/parts").is_empty(), "not one a key");
    for _ in 0..20 {
        rt.frame(0.05);
    }
    let asked = sent_to(&sent, "rubric/parts");
    assert_eq!(asked.len(), 1, "{asked:?}");
    assert_eq!(asked[0]["params"]["words"], "xyz");
    // More typed before the answer: the answer for "xyz" changes nothing.
    rt.ime(Ime::Commit("w".into()));
    rt.frame(0.05);
    for _ in 0..20 {
        rt.frame(0.05);
    }
    let newer = sent_to(&sent, "rubric/parts");
    assert_eq!(newer[0]["params"]["words"], "xyzw");
    let before = rt.state.panels.last().unwrap().rows.clone();
    answer(&mut rt, &asked[0], json!({ "parts": [{ "name": "timeline", "description": "x" }] }));
    assert_eq!(rt.state.panels.last().unwrap().rows, before);
    answer(&mut rt, &newer[0], json!({ "parts": [{ "name": "steps", "description": "Steps" }] }));
    assert!(rows(&rt).contains(&"part:steps".to_string()));
    assert_eq!(rt.state.field.text, "xyzw", "the field keeps what was typed");
}

#[test]
fn insert_part_finds_by_name_and_description_at_once_and_asks_server_only_when_empty() {
    let parts = json!([
        { "name": "tide-table", "description": "A chart of tides.", "own": true },
        { "name": "callout", "description": "A short note, such as a tip or a warning.", "group": "Writing" },
        { "name": "quote", "description": "Words as said.", "group": "Writing" },
        { "name": "sidenote", "description": "A warning beside the quote.", "group": "Writing" },
        { "name": "steps", "description": "Numbered points.", "group": "Lists and steps" }
    ]);
    let (mut rt, sent) = insert_list(parts);
    // "quo" lists quote before sidenote (name beats description) in the same frame, with no request.
    for ch in ["q", "u", "o"] {
        rt.ime(Ime::Commit(ch.into()));
        rt.frame(1.0 / 60.0);
    }
    assert_eq!(rows(&rt), ["find", "part:quote", "part:sidenote", "draft"]);
    for _ in 0..20 {
        rt.frame(0.05);
    }
    assert!(sent_to(&sent, "rubric/parts").is_empty(), "matched locally: nothing asked");

    // Emptying the field brings the groups back at once, with no request.
    for _ in 0..3 {
        press(&mut rt, Key::Backspace);
    }
    assert_eq!(rows(&rt), ["find", "group:Custom", "group:Writing", "group:Lists and steps", "draft"]);
    for _ in 0..20 {
        rt.frame(0.05);
    }
    assert!(sent_to(&sent, "rubric/parts").is_empty());

    // A description word finds callout and sidenote at once.
    rt.ime(Ime::Commit("warning".into()));
    rt.frame(1.0 / 60.0);
    assert_eq!(rows(&rt), ["find", "part:callout", "part:sidenote", "draft"]);
    assert!(sent_to(&sent, "rubric/parts").is_empty());

    // Words that find nothing clear the list and ask the server after the pause.
    rt.ime(Ime::Commit(" of storms".into()));
    rt.frame(0.05);
    assert_eq!(rows(&rt), ["find", "draft"]);
    assert!(sent_to(&sent, "rubric/parts").is_empty());
    for _ in 0..20 {
        rt.frame(0.05);
    }
    let asked = sent_to(&sent, "rubric/parts");
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0]["params"]["words"], "warning of storms");
    answer(&mut rt, &asked[0], json!({ "parts": [{ "name": "callout", "description": "A short note." }] }));
    assert_eq!(rows(&rt), ["find", "part:callout", "draft"]);
}

#[test]
fn return_in_insert_part_field_takes_the_first_found_part() {
    let (mut rt, sent) = insert_list(catalog());
    for ch in ["q", "u", "o"] {
        rt.ime(Ime::Commit(ch.into()));
        rt.frame(1.0 / 60.0);
    }
    assert_eq!(rows(&rt), ["find", "part:quote", "draft"]);
    press(&mut rt, Key::Enter);
    assert_eq!(rt.state.edit.text, "a\n::: quote\n:::\nb");
    assert!(rt.state.panels.is_empty());
    assert!(sent_to(&sent, "rubric/parts").is_empty());
}

#[test]
fn insert_part_on_the_empty_last_line_places_it_there_not_on_an_earlier_empty_line() {
    let (mut rt, sent) = on_line("a\n\nb\n", 3);
    poll(&mut rt);
    press(&mut rt, Key::Tab);
    press(&mut rt, Key::Enter);
    let asked = sent_to(&sent, "rubric/parts");
    answer(&mut rt, &asked[0], json!({ "parts": catalog() }));
    for ch in ["q", "u", "o"] {
        rt.ime(Ime::Commit(ch.into()));
        rt.frame(1.0 / 60.0);
    }
    press(&mut rt, Key::Enter);
    assert_eq!(rt.state.edit.text, "a\n\nb\n::: quote\n:::");
}

#[test]
fn a_group_opens_its_parts_beside_and_moving_there_draws_them() {
    let (mut rt, sent) = insert_list(catalog());
    press(&mut rt, Key::Down);
    press(&mut rt, Key::Down);
    assert_eq!(rt.state.panels[0].active_id(), Some("group:Writing"));
    let _ = peeks(&sent);
    press(&mut rt, Key::Right);
    assert_eq!((top(&rt).as_deref(), rt.state.panels.len()), (Some("insert-group"), 2), "beside the list");
    assert_eq!(rows(&rt), ["part:quote", "part:divider"]);
    assert_eq!(peeks(&sent).last(), Some(&json!("quote")), "the part with the focus is drawn");
    press(&mut rt, Key::Down);
    assert_eq!(peeks(&sent), [json!("divider")]);
    press(&mut rt, Key::Escape);
    assert_eq!(top(&rt).as_deref(), Some("insert"));
    assert_eq!(peeks(&sent), [Value::Null]);
    press(&mut rt, Key::Escape);
    assert!(rt.state.panels.is_empty());
    assert_eq!(rt.state.edit.text, "a\n\nb");
}

#[test]
fn return_on_a_groups_part_writes_it_as_one_undo() {
    let (mut rt, _sent) = insert_list(catalog());
    press(&mut rt, Key::Down);
    press(&mut rt, Key::Down);
    press(&mut rt, Key::Enter);
    assert_eq!(top(&rt).as_deref(), Some("insert-group"), "Return opens the group too");
    press(&mut rt, Key::Enter);
    assert_eq!(rt.state.edit.text, "a\n::: quote\n:::\nb");
    assert!(rt.state.panels.is_empty());
    cmd(&mut rt, Key::Command('z'));
    assert_eq!(rt.state.edit.text, "a\n\nb");
}

#[test]
fn a_long_list_keeps_its_field_in_place_while_its_rows_scroll() {
    let many: Vec<Value> = (0..40).map(|i| json!({ "name": format!("part-{i}"), "description": "x" })).collect();
    let (mut rt, sent) = insert_list(catalog());
    rt.ime(Ime::Commit("z".into()));
    for _ in 0..20 {
        rt.frame(0.05);
    }
    let asked = sent_to(&sent, "rubric/parts");
    answer(&mut rt, &asked[0], json!({ "parts": many }));
    settle(&mut rt);
    let rect = |rt: &Runtime<State>, key: &str| rt.elements().into_iter().find(|e| e.key.as_deref() == Some(key)).unwrap_or_else(|| panic!("no {key}")).rect;
    let panel = rect(&rt, "panel-0");
    assert!(panel[3] <= rubric_app::panel::FIELD + rubric_app::panel::SEP + 12.0 * rubric_app::panel::ITEM + 12.0, "at most twelve rows: {panel:?}");
    let field = rect(&rt, "row-insert-find");
    for _ in 0..30 {
        press(&mut rt, Key::Down);
    }
    settle(&mut rt);
    assert_eq!(rt.state.panels[0].active_id(), Some("part:part-29"));
    assert_eq!(rect(&rt, "row-insert-find"), field, "the field stays put");
    let row = rect(&rt, "row-insert-part:part-29");
    assert!(row[1] >= panel[1] && row[1] + row[3] <= panel[1] + panel[3] + 0.5, "the row is scrolled into view: {row:?} in {panel:?}");
}

#[test]
fn draft_new_part_in_insert_part_writes_the_new_line_and_drafts() {
    let (mut rt, sent) = insert_list(catalog());
    rt.ime(Ime::Commit("a tide clock".into()));
    rt.frame(1.0 / 60.0);
    cmd(&mut rt, Key::Enter);
    assert_eq!(rt.state.edit.text, "a\n::: new: a tide clock\n:::\nb");
    let built = drafts(&sent);
    assert_eq!((built[0]["params"]["action"].as_str(), built[0]["params"]["line"].as_u64()), (Some("build"), Some(1)));
}

#[test]
fn a_line_of_words_that_is_no_part_offers_the_best_part_and_a_new_one() {
    let (mut rt, sent) = on_line("::: three steps\n:::", 0);
    rt.update(|s, _| s.edit.set_caret(3));
    press(&mut rt, Key::Tab);
    let asked = sent_to(&sent, "rubric/part");
    answer(&mut rt, &asked[0], Value::Null);
    let parts = sent_to(&sent, "rubric/parts");
    assert_eq!(parts[0]["params"]["words"], "three steps");
    answer(&mut rt, &parts[0], json!({ "parts": [{ "name": "steps", "description": "Steps" }, { "name": "timeline", "description": "x" }] }));
    assert_eq!(rows(&rt), ["part:steps", "similar", "draft"]);
    press(&mut rt, Key::Enter);
    assert_eq!(rt.state.edit.text, "::: steps\n:::");
}

/// Right-click on the middle of visual line `line` of `"editor"` (using `Runtime::text_line`).
fn right_click_line(rt: &mut Runtime<State>, line: u32) -> [f32; 4] {
    let start = rubric_app::position::line_range(&rt.state.edit.text, line).start;
    let box_ = rt.text_line("editor", start).expect("line laid out").rect;
    let (x, y) = (box_[0] + 10.0, box_[1] + box_[3] * 0.5);
    rt.secondary_down(x, y);
    rt.secondary_up(x, y);
    rt.frame(1.0 / 60.0);
    rt.frame(1.0 / 60.0);
    box_
}

#[test]
fn right_click_on_a_part_line_moves_the_caret_sends_part_and_hangs_from_that_line() {
    let text = "first line\nsecond line\nthird line\n::: quote\nBody.\n:::";
    let (mut rt, sent) = on_line(text, 0);
    let box_ = right_click_line(&mut rt, 3);
    assert_eq!(rubric_app::position::line_char(&rt.state.edit.text, rt.state.edit.focus).0, 3);
    let all: Vec<Value> = std::iter::from_fn(|| sent.try_recv().ok()).collect();
    let asked = all.iter().find(|m| m["method"] == "rubric/part").expect("rubric/part");
    let draft_asked = all.iter().find(|m| m["method"] == "rubric/draft").expect("rubric/draft");
    assert_eq!(asked["params"]["line"], 3);
    assert_eq!(draft_asked["params"]["line"], 3);
    answer(&mut rt, asked, json!({ "name": "quote", "kind": "catalog", "uses": { "blocks": 1, "pages": 1 }, "close": 5, "settings": [], "look": [] }));
    answer(&mut rt, draft_asked, json!({ "words": "quote", "of": "quote", "catalog": true }));
    settle(&mut rt);
    let panel = rect_of(&rt, "panel-0");
    assert!((panel[0] - box_[0]).abs() < 1.5, "panel x {} != line x {}", panel[0], box_[0]);
    assert!((panel[1] - (box_[1] + box_[3] + rubric_app::panel::GAP)).abs() < 1.5, "panel y {} != under line {}", panel[1], box_[1] + box_[3]);
}

#[test]
fn right_click_on_a_new_line_opens_the_draft_menu_at_that_line() {
    let text = "first\nsecond\n::: new: a tide clock\n:::";
    let (mut rt, sent) = on_line(text, 0);
    let box_ = right_click_line(&mut rt, 2);
    assert_eq!(rubric_app::position::line_char(&rt.state.edit.text, rt.state.edit.focus).0, 2);
    let asked = sent_to(&sent, "rubric/draft");
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0]["params"]["line"], 2);
    answer(&mut rt, &asked[0], json!({ "words": "a tide clock" }));
    settle(&mut rt);
    assert_eq!(top(&rt).as_deref(), Some("draft"));
    assert_eq!(rows(&rt), ["build"]);
    let panel = rect_of(&rt, "panel-0");
    assert!((panel[1] - (box_[1] + box_[3] + rubric_app::panel::GAP)).abs() < 1.5, "panel y {} != under line {}", panel[1], box_[1] + box_[3]);
}

#[test]
fn right_click_on_an_empty_line_opens_insert_menu_at_that_line() {
    let text = "first\nsecond\nthird\n\nfourth";
    let (mut rt, sent) = on_line(text, 0);
    let line0 = rt.text_line("editor", 0).unwrap().rect;
    let box_ = right_click_line(&mut rt, 3);
    assert!(box_[1] > line0[1] + 40.0);
    assert_eq!(rubric_app::position::line_char(&rt.state.edit.text, rt.state.edit.focus).0, 3);
    assert_eq!(top(&rt).as_deref(), Some("insert-menu"));
    let all_ids: Vec<&str> = rt.state.panels[0].rows.iter().filter_map(|r| r.id()).collect();
    assert_eq!(all_ids.first(), Some(&"insert"), "the empty line's insert menu: {all_ids:?}");
    assert!(sent_to(&sent, "rubric/part").is_empty());
    assert!(sent_to(&sent, "rubric/draft").is_empty());
    settle(&mut rt);
    let panel = rect_of(&rt, "panel-0");
    assert!((panel[0] - box_[0]).abs() < 1.5, "panel x {} != line x {}", panel[0], box_[0]);
    assert!((panel[1] - (box_[1] + box_[3] + rubric_app::panel::GAP)).abs() < 1.5, "panel y {} != under line {} (line0 was {})", panel[1], box_[1] + box_[3], line0[1]);
}

#[test]
fn right_click_on_writing_opens_cut_copy_paste_at_that_line_and_sends_nothing() {
    let text = "first line\nsecond line\nthird line\nfourth line";
    let (mut rt, sent) = on_line(text, 0);
    let box_ = right_click_line(&mut rt, 3);
    assert_eq!(rubric_app::position::line_char(&rt.state.edit.text, rt.state.edit.focus).0, 3);
    assert_eq!(top(&rt).as_deref(), Some("insert-menu"));
    let all_ids: Vec<&str> = rt.state.panels[0].rows.iter().filter_map(|r| r.id()).collect();
    assert_eq!(all_ids, ["cut", "copy", "paste"]);
    // Cut and Copy are dimmed when nothing is selected; Paste takes focus.
    assert_eq!(rows(&rt), ["paste"]);
    assert!(sent_to(&sent, "rubric/part").is_empty());
    assert!(sent_to(&sent, "rubric/draft").is_empty());
    assert!(sent_to(&sent, "rubric/parts").is_empty());
    settle(&mut rt);
    let panel = rect_of(&rt, "panel-0");
    assert!((panel[1] - (box_[1] + box_[3] + rubric_app::panel::GAP)).abs() < 1.5, "panel y {} != under line {}", panel[1], box_[1] + box_[3]);
}

#[test]
fn right_click_with_a_pick_showing_keeps_the_text_and_opens_the_menu() {
    let (mut rt, sent) = with_ghost("a\n::: a quote\n:::", 1, json!({ "line": 1, "text": "::: quote" }));
    assert!(rt.find("ghost").is_some());
    right_click_line(&mut rt, 1);
    assert_eq!(rt.state.edit.text, "a\n::: a quote\n:::", "right-click must not accept the pick");
    let asked = sent_to(&sent, "rubric/part");
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0]["params"]["line"], 1);
    answer(&mut rt, &asked[0], Value::Null);
    let parts = sent_to(&sent, "rubric/parts");
    assert_eq!(parts[0]["params"]["words"], "a quote");
    answer(&mut rt, &parts[0], json!({ "parts": [{ "name": "quote", "description": "Quote" }] }));
    assert_eq!(top(&rt).as_deref(), Some("words-menu"));
    assert_eq!(rt.state.edit.text, "a\n::: a quote\n:::");
}

#[test]
fn right_click_inside_a_selection_keeps_it_and_enables_copy() {
    let text = "Hello world here\nsecond line";
    let mut rt = runtime(text, 0);
    rt.update(|s, _| {
        s.edit.set_selection(0, 11);
        s.last_range = (0, 11);
    });
    rt.frame(1.0 / 60.0);
    let box_ = rt.text_line("editor", 0).unwrap().rect;
    // Click near the middle of "Hello world" (inside bytes 0..11).
    let (x, y) = (box_[0] + 24.0, box_[1] + box_[3] * 0.5);
    rt.secondary_down(x, y);
    rt.secondary_up(x, y);
    rt.frame(1.0 / 60.0);
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.edit.range(), (0, 11), "selection stays");
    assert_eq!(top(&rt).as_deref(), Some("insert-menu"));
    assert_eq!(rows(&rt), ["cut", "copy", "paste"], "Cut and Copy are not dimmed");
}

#[test]
fn right_click_with_a_panel_open_on_another_line_closes_it_and_opens_the_pressed_lines_panel() {
    let text = "\nsecond line\nthird line\nfourth line\nfifth line\nsixth line\nseventh line\neighth line\nninth line";
    let (mut rt, _sent) = on_line(text, 0);
    press(&mut rt, Key::Tab);
    assert_eq!(rt.state.panels.len(), 1);
    assert_eq!(rt.state.panels[0].rows.iter().find_map(|r| r.id()), Some("insert"), "the empty line's insert menu");
    // One right-click below the menu: it closes and line 8's opens in its place.
    let box_ = right_click_line(&mut rt, 8);
    assert_eq!(rubric_app::position::line_char(&rt.state.edit.text, rt.state.edit.focus).0, 8);
    assert_eq!(rt.state.panels.len(), 1);
    assert_eq!(rt.state.panels[0].rows.iter().filter_map(|r| r.id()).collect::<Vec<_>>(), ["cut", "copy", "paste"]);
    settle(&mut rt);
    let panel = rect_of(&rt, "panel-0");
    assert!((panel[1] - (box_[1] + box_[3] + rubric_app::panel::GAP)).abs() < 1.5, "panel y {} != under line 8 {}", panel[1], box_[1] + box_[3]);
}

#[test]
fn tab_on_a_change_pick_opens_the_panel_at_the_line_from_the_first_frame() {
    let text = "line zero\nline one\nline two\nline three\n::: quote cite=a : torn edge\nWords.\n:::";
    let line = 4u32;
    let end = rubric_app::position::line_range(text, line).end;
    let mut s = State::open(PathBuf::from("/nonexistent/post.md"), text.to_string());
    s.edit.set_caret(end);
    s.width = 1400.0;
    let mut rt = Runtime::with_text(s, rubric_app::view, (1400.0, 900.0), Env::new(false, 1.0), rubric_app::fonts::text_system());
    rt.frame(0.0);
    let (client, sent) = rubric_app::lsp::Client::recording();
    rt.update(|s, _| rubric_app::state::connected(s, client));
    rt.frame(1.0 / 60.0);
    let asked = std::iter::from_fn(|| sent.try_recv().ok()).find(|m| m["method"] == "textDocument/inlineCompletion").expect("asked");
    let ch = rubric_app::position::line_char(text, end).1;
    let pick = json!([{
        "insertText": " ⇒ change quote",
        "range": { "start": { "line": line, "character": ch }, "end": { "line": line, "character": ch } },
        "command": { "title": "Pin", "command": "rubric.pin", "arguments": [{ "line": line, "text": "::: quote cite=a : torn edge", "change": true }] }
    }]);
    rt.update(|s, tx| {
        rubric_app::state::incoming(s, Incoming::Response { id: asked["id"].as_i64().unwrap(), result: Ok(pick) });
        rubric_app::state::follow_up(s, tx);
    });
    rt.frame(1.0 / 60.0);
    let box_ = rt.text_line("editor", rubric_app::position::line_range(text, line).start).unwrap().rect;
    while sent.try_recv().is_ok() {}

    press(&mut rt, Key::Tab);
    let reqs: Vec<Value> = std::iter::from_fn(|| sent.try_recv().ok()).collect();
    let part_req = reqs.iter().find(|m| m["method"] == "rubric/part").expect("rubric/part");
    let draft_req = reqs.iter().find(|m| m["method"] == "rubric/draft").expect("rubric/draft");
    let part_ans = json!({ "name": "quote", "kind": "catalog", "uses": { "blocks": 1, "pages": 1 }, "close": 6, "settings": [], "look": [] });
    rt.update(|s, tx| {
        rubric_app::state::incoming(s, Incoming::Response { id: part_req["id"].as_i64().unwrap(), result: Ok(part_ans) });
        rubric_app::state::follow_up(s, tx);
    });
    let draft_ans = json!({ "words": "quote", "of": "quote", "catalog": true, "change": { "words": "torn edge", "colon": 17 } });
    rt.update(|s, tx| {
        rubric_app::state::incoming(s, Incoming::Response { id: draft_req["id"].as_i64().unwrap(), result: Ok(draft_ans) });
        rubric_app::state::follow_up(s, tx);
    });

    // The panel at the line: the menu, or Change in its place where the pane has no room for both.
    let first_panel = |rt: &Runtime<State>| {
        rt.elements().into_iter().find(|e| matches!(e.key.as_deref(), Some("panel-0" | "panel-1")) && !e.exiting).expect("a panel").rect
    };
    // Check the very first frame the panel is drawn and every frame after while settling.
    // The insertion transition scales from 0.98 around the panel's center (~2.8 pt inset on frame 0).
    let expected_x = box_[0];
    let expected_y = box_[1] + box_[3] + rubric_app::panel::GAP;
    for f in 0..20 {
        rt.frame(1.0 / 60.0);
        let anchor = rect_of(&rt, "panel-anchor");
        assert!((anchor[0] - box_[0]).abs() < 0.5, "frame {f}: anchor x {} != line x {}", anchor[0], box_[0]);
        assert!((anchor[1] - box_[1]).abs() < 0.5, "frame {f}: anchor y {} != line y {}", anchor[1], box_[1]);
        let panel = first_panel(&rt);
        assert!((panel[0] - expected_x).abs() < 4.0, "frame {f}: panel x {} != line x {expected_x}", panel[0]);
        assert!((panel[1] - expected_y).abs() < 4.0, "frame {f}: panel y {} != under line {expected_y}", panel[1]);
    }
    settle(&mut rt);
    let panel = first_panel(&rt);
    assert!((panel[0] - expected_x).abs() < 0.5, "settled panel x {} != line x {expected_x}", panel[0]);
    assert!((panel[1] - expected_y).abs() < 0.5, "settled panel y {} != under line {expected_y}", panel[1]);
    assert!(field_focused(&rt), "Change… field has the keys");
}

#[test]
fn tab_on_a_part_sends_both_requests_together_and_opens_whichever_answers_first() {
    for draft_first in [false, true] {
        let (mut rt, sent) = on_line(QUOTE, 1);
        press(&mut rt, Key::Tab);
        let reqs: Vec<Value> = std::iter::from_fn(|| sent.try_recv().ok()).collect();
        let part_req = reqs.iter().find(|m| m["method"] == "rubric/part").expect("rubric/part sent");
        let draft_req = reqs.iter().find(|m| m["method"] == "rubric/draft").expect("rubric/draft sent");
        assert!(draft_req["params"].get("action").is_none());
        let part_ans = quote("catalog");
        let draft_ans = json!({ "words": "A quote", "of": "quote", "catalog": true });
        if draft_first {
            answer(&mut rt, draft_req, draft_ans);
            assert!(rt.state.panels.is_empty(), "waits for rubric/part");
            answer(&mut rt, part_req, part_ans);
        } else {
            answer(&mut rt, part_req, part_ans);
            assert!(rt.state.panels.is_empty(), "waits for rubric/draft");
            answer(&mut rt, draft_req, draft_ans);
        }
        assert_eq!(top(&rt).as_deref(), Some("part"), "draft_first={draft_first}");
    }
}

#[test]
fn no_part_and_a_draft_answer_opens_the_words_menu_once() {
    for draft_first in [false, true] {
        let (mut rt, sent) = on_line("::: three steps\n:::", 0);
        rt.update(|s, _| s.edit.set_caret(3));
        press(&mut rt, Key::Tab);
        let reqs: Vec<Value> = std::iter::from_fn(|| sent.try_recv().ok()).collect();
        let part_req = reqs.iter().find(|m| m["method"] == "rubric/part").expect("rubric/part");
        let draft_req = reqs.iter().find(|m| m["method"] == "rubric/draft").expect("rubric/draft");
        if draft_first {
            answer(&mut rt, draft_req, Value::Null);
            assert!(rt.state.panels.is_empty());
            assert!(sent_to(&sent, "rubric/parts").is_empty());
            answer(&mut rt, part_req, Value::Null);
        } else {
            answer(&mut rt, part_req, Value::Null);
            answer(&mut rt, draft_req, Value::Null);
        }
        let parts = sent_to(&sent, "rubric/parts");
        assert_eq!(parts.len(), 1, "rubric/parts asked once (draft_first={draft_first})");
        answer(&mut rt, &parts[0], json!({ "parts": [{ "name": "steps", "description": "Steps" }] }));
        assert_eq!(top(&rt).as_deref(), Some("words-menu"));
        assert_eq!(rt.state.panels.len(), 1);
    }
}

#[test]
fn text_changed_between_the_two_answers_opens_nothing() {
    let (mut rt, sent) = on_line(QUOTE, 1);
    press(&mut rt, Key::Tab);
    let reqs: Vec<Value> = std::iter::from_fn(|| sent.try_recv().ok()).collect();
    let part_req = reqs.iter().find(|m| m["method"] == "rubric/part").expect("rubric/part");
    let draft_req = reqs.iter().find(|m| m["method"] == "rubric/draft").expect("rubric/draft");
    answer(&mut rt, part_req, quote("catalog"));
    assert!(rt.state.panels.is_empty());
    // Text changes on that line before the second answer arrives.
    rt.ime(Ime::Commit("x".into()));
    rt.frame(1.0 / 60.0);
    answer(&mut rt, draft_req, json!({ "words": "A quote", "of": "quote", "catalog": true }));
    assert!(rt.state.panels.is_empty(), "changed line opens nothing");
}

fn diag(uri: &str, list: Value) -> Incoming {
    Incoming::Notification { method: "textDocument/publishDiagnostics".into(), params: json!({ "uri": uri, "diagnostics": list }) }
}

fn note(code: &str, line: u32, data: Value) -> Value {
    json!({ "source": "rubric", "code": code, "range": { "start": { "line": line, "character": 0 }, "end": { "line": line, "character": 10 } }, "message": "m", "data": data })
}

/// Checks that at least one painted rect instance sits inside `edge_rect` with `want` color.
fn has_bar_color(rt: &Runtime<State>, edge_rect: [f32; 4], want: rune::Color) -> bool {
    let eps = 0.02;
    let srgb = rt.srgb_blend();
    let enc = |v: f32| if srgb { if v <= 0.0031308 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 } } else { v };
    let target = [enc(want.r) * want.a, enc(want.g) * want.a, enc(want.b) * want.a];
    let scale = rt.window_scale();
    let [ex, ey, ew, eh] = edge_rect.map(|v| v * scale);
    rt.instances.iter().any(|inst| {
        let r = inst.rect;
        let inside = r[0] >= ex - 1.5 && r[0] + r[2] <= ex + ew + 1.5 && r[1] >= ey - 1.5 && r[1] + r[3] <= ey + eh + 1.5;
        let c = inst.fill;
        let same = (c[0] - target[0]).abs() < eps && (c[1] - target[1]).abs() < eps && (c[2] - target[2]).abs() < eps;
        inside && same
    })
}

#[test]
fn a_new_line_has_its_edge_and_label_for_every_state_and_no_other_line_does() {
    let text = "plain line\n::: new: a tide clock\n:::\nanother line";
    let mut rt = runtime(text, 0);
    // Layout runs on frame 0; editor_laid_out measures draft line on frame 1; drawn on frame 2.
    rt.frame(1.0 / 60.0);
    rt.frame(1.0 / 60.0);
    let p = rt.state.look.palette;
    let ed = rect_of(&rt, "editor");
    let line_box = rt.text_line("editor", rubric_app::position::line_range(text, 1).start).unwrap().rect;
    let edge = rect_of(&rt, "draft-edge-1");
    assert!(rt.find("draft-edge-0").is_none() && rt.find("draft-edge-2").is_none() && rt.find("draft-edge-3").is_none(), "no other line has a bar");
    assert!(edge[0] + edge[2] < ed[0] - 10.0, "bar sits left of the writing, never under the first letter: {edge:?} vs {ed:?}");
    assert!(edge[1] >= line_box[1] && edge[1] + edge[3] <= line_box[1] + line_box[3] + 0.5, "bar sits over line 1: {edge:?} vs {line_box:?}");
    assert!(has_bar_color(&rt, edge, p.ink3), "not started bar is ink3");
    let label = rect_of(&rt, "draft-label-1");
    let pane = rt.state.pane;
    assert!((label[1] - line_box[1]).abs() < 1.0, "label at line y: {label:?} vs {line_box:?}");
    assert!(label[0] >= pane[0] && label[0] + label[2] <= pane[0] + pane[2] + 0.5, "label inside writing pane: {label:?} in {pane:?}");

    let uri = rt.state.uri.clone();
    // Drafting: accent color.
    tell(&mut rt, diag(&uri, json!([note("drafting", 1, json!({ "status": "drafting", "started": 0 }))])));
    settle(&mut rt);
    assert!(has_bar_color(&rt, rect_of(&rt, "draft-edge-1"), p.accent), "drafting bar is accent");
    assert!(rt.find("draft-label-1").is_some());

    // Ready: accent color, and stays completely idle once settled.
    tell(&mut rt, diag(&uri, json!([note("draft-ready", 1, json!({ "status": "ready", "name": "tide-clock", "settings": [] }))])));
    let mut frames = 0;
    while frames < 240 && rt.frame(1.0 / 60.0) {
        frames += 1;
    }
    assert!(frames < 240, "ready line settled without looping forever (frames={frames})");
    assert!(has_bar_color(&rt, rect_of(&rt, "draft-edge-1"), p.accent), "ready bar is accent");
    assert!(rt.find("draft-label-1").is_some());
    assert!(!rt.frame(1.0 / 60.0), "ready line asks for no frame while untouched");
    // No app-scheduled wake (note: focused text_input keeps its own caret blink timer if any).
    let before_boxes = rt.state.draft_boxes_for;
    assert!(!rt.frame(1.0 / 60.0), "still idle on the next frame");
    assert_eq!(rt.state.draft_boxes_for, before_boxes);

    // Failed: fail color.
    tell(&mut rt, diag(&uri, json!([note("draft-failed", 1, json!({ "status": "failed", "message": "oops" }))])));
    settle(&mut rt);
    assert!(has_bar_color(&rt, rect_of(&rt, "draft-edge-1"), p.fail), "failed bar is fail");
    assert!(rt.find("draft-label-1").is_some());
}

#[test]
fn a_part_line_has_a_bar_and_label_while_its_variant_drafts_and_none_once_kept() {
    let text = "before\n::: quote : torn edge\nWords.\n:::";
    let mut rt = runtime(text, 0);
    rt.frame(1.0 / 60.0);
    assert!(rt.find("draft-edge-1").is_none() && rt.find("draft-label-1").is_none());
    let uri = rt.state.uri.clone();
    let p = rt.state.look.palette;
    tell(&mut rt, diag(&uri, json!([note("drafting", 1, json!({ "status": "drafting", "started": 0 }))])));
    rt.frame(1.0 / 60.0);
    assert!(has_bar_color(&rt, rect_of(&rt, "draft-edge-1"), p.accent));
    assert!(rt.find("draft-label-1").is_some());
    // Kept: diagnostic leaves, line becomes the variant.
    tell(&mut rt, diag(&uri, json!([])));
    rt.frame(1.0 / 60.0);
    assert!(rt.find("draft-edge-1").is_none() && rt.find("draft-label-1").is_none(), "gone once kept");
}

#[test]
fn a_draft_label_follows_scrolling_hides_offscreen_and_on_overlap_and_goes_on_cancel() {
    let text = format!("{}::: new: a tide clock\n:::\n{}", "Line before.\n\n".repeat(4), "Line after.\n\n".repeat(30));
    let at = 8u32;
    let (mut rt, sent) = on_line(&text, at);
    rt.frame(1.0 / 60.0);
    rt.frame(1.0 / 60.0);
    let before_ed = rect_of(&rt, "editor");
    let before_label = rect_of(&rt, "draft-label-8");
    let before_edge = rect_of(&rt, "draft-edge-8");
    let pane = rect_of(&rt, "writing");
    rt.wheel(pane[0] + 4.0, pane[1] + pane[3] - 10.0, -60.0);
    settle(&mut rt);
    let delta = rect_of(&rt, "editor")[1] - before_ed[1];
    assert!(delta < -1.0, "scrolled: {delta}");
    let after_label = rect_of(&rt, "draft-label-8");
    let after_edge = rect_of(&rt, "draft-edge-8");
    assert!((after_label[1] - (before_label[1] + delta)).abs() < 1.0, "label followed scroll: {after_label:?} vs {before_label:?} + {delta}");
    assert!((after_edge[1] - (before_edge[1] + delta)).abs() < 1.0, "edge followed scroll");

    // Scroll far enough down that line 8 is out of the pane: draws nothing.
    for _ in 0..10 {
        rt.wheel(pane[0] + 4.0, pane[1] + pane[3] - 10.0, -200.0);
        settle(&mut rt);
    }
    assert!(rt.find("draft-label-8").is_none() && rt.find("draft-edge-8").is_none(), "scrolled out of pane draws nothing");

    // Scroll back up to top.
    for _ in 0..15 {
        rt.wheel(pane[0] + 4.0, pane[1] + pane[3] - 10.0, 200.0);
        settle(&mut rt);
    }
    assert!(rt.find("draft-label-8").is_some());

    // Long line reaching the label: label is hidden, edge stays.
    let long = "::: new: a very long description of a tide table that reaches all the way across the writing column to the right edge";
    rt.update(|s, tx| {
        rubric_app::part::set_line(&mut s.edit, at, long);
        rubric_app::state::changed(s);
        rubric_app::state::sync_draft_boxes(s, tx);
    });
    settle(&mut rt);
    assert!(rt.find("draft-edge-8").is_some(), "edge still shows on a long line");
    assert!(rt.find("draft-label-8").is_none(), "label is hidden when text reaches it");

    // Back to short, then canceled via server replace: both edge and label are gone.
    rt.update(|s, tx| {
        rubric_app::part::set_line(&mut s.edit, at, "::: new: a tide clock");
        rubric_app::state::changed(s);
        rubric_app::state::sync_draft_boxes(s, tx);
    });
    settle(&mut rt);
    assert!(rt.find("draft-label-8").is_some());
    press(&mut rt, Key::Tab);
    let look = drafts(&sent);
    answer(&mut rt, &look[0], json!({ "words": "a tide clock", "status": "ready", "name": "tide-clock" }));
    press(&mut rt, Key::Down);
    press(&mut rt, Key::Down);
    press(&mut rt, Key::Down);
    press(&mut rt, Key::Enter);
    let cancel = drafts(&sent);
    assert_eq!(cancel[0]["params"]["action"], "cancel");
    answer(&mut rt, &cancel[0], json!({ "replace": "::: a tide clock" }));
    settle(&mut rt);
    assert!(rt.find("draft-edge-8").is_none() && rt.find("draft-label-8").is_none(), "gone when canceled");
}

/// From David's row E15 (2026-11-26): the bar and label stay on their line when the text
/// around it changes. Each edit is checked after the frames settle.
#[test]
fn a_draft_edge_stays_on_its_line_through_edits_around_it() {
    // Only the frames the window would draw: one, then as many as the runtime asks for.
    fn idle(rt: &mut Runtime<State>) {
        let mut n = 0;
        while rt.frame(1.0 / 60.0) && n < 240 {
            n += 1;
        }
    }
    let text = "plain line\n\n::: new: a failing bell\n:::\n\nanother line";
    let on_line = |rt: &Runtime<State>, what: &str| {
        let t = rt.state.edit.text.clone();
        let n = t.split('\n').position(|l| l.starts_with("::: new:")).unwrap() as u32;
        let line_box = rt.text_line("editor", rubric_app::position::line_range(&t, n).start).unwrap().rect;
        let edge = rect_of(rt, &format!("draft-edge-{n}"));
        assert!(edge[1] >= line_box[1] - 0.5 && edge[1] + edge[3] <= line_box[1] + line_box[3] + 0.5, "{what}: bar {edge:?} is not on line {n} at {line_box:?}");
    };
    // Return at the end of the `new:` line, then letters on the line it made.
    let end = text.find("bell").unwrap() + 4;
    let mut rt = runtime(text, end);
    idle(&mut rt);
    on_line(&rt, "at the start");
    press(&mut rt, Key::Enter);
    idle(&mut rt);
    on_line(&rt, "Return after the line");
    for ch in ["a", "h", "l"] {
        rt.ime(Ime::Commit(ch.into()));
    }
    idle(&mut rt);
    on_line(&rt, "letters under the line");
    // Return on the empty line above it.
    let mut rt = runtime(text, text.find("\n\n").unwrap() + 1);
    idle(&mut rt);
    press(&mut rt, Key::Enter);
    idle(&mut rt);
    on_line(&rt, "Return above the line");
    // A long word typed at the line's end until it wraps, then Return before the word.
    let mut rt = runtime(text, end);
    idle(&mut rt);
    let word = "ahlkjadfjsjdklfjkfkljlkasdjfkljadfjallsdfjasdfasdflkjasdflkjasdflkjadflkjasdflaksdjfasdf";
    for (i, ch) in word.chars().enumerate() {
        rt.ime(Ime::Commit(ch.to_string()));
        if i % 20 == 19 {
            idle(&mut rt);
            on_line(&rt, "typing a long word on the line");
        }
    }
    idle(&mut rt);
    on_line(&rt, "a long word on the line");
    caret_to(&mut rt, end);
    press(&mut rt, Key::Enter);
    idle(&mut rt);
    on_line(&rt, "Return before the long word");
    // In a long post, where an edit scrolls the writing to keep the caret in view.
    for before in [20usize, 24, 28, 32, 36, 40] {
        let long = format!("{}{text}\n\n{}", "Line before.\n\n".repeat(before), "Line after.\n\n".repeat(40));
        let end = long.find("bell").unwrap() + 4;
        let mut rt = runtime(&long, end);
        idle(&mut rt);
        caret_to(&mut rt, end);
        idle(&mut rt);
        for n in 0..6 {
            press(&mut rt, Key::Enter);
            idle(&mut rt);
            on_line(&rt, &format!("{before} lines before, Return {n} in a long post"));
            rt.ime(Ime::Commit("word".into()));
            idle(&mut rt);
            on_line(&rt, &format!("{before} lines before, a word after Return {n}"));
        }
    }
    // A letter on the empty line above it.
    let mut rt = runtime(text, text.find("\n\n").unwrap() + 1);
    idle(&mut rt);
    rt.ime(Ime::Commit("x".into()));
    idle(&mut rt);
    on_line(&rt, "a letter above the line");
    // Backspace joining the two lines above it.
    let mut rt = runtime(text, text.find("\n\n").unwrap() + 1);
    idle(&mut rt);
    press(&mut rt, Key::Backspace);
    idle(&mut rt);
    on_line(&rt, "a line taken away above");
}

fn cmd_key(rt: &mut Runtime<State>, ch: char, shift: bool) {
    rt.key(KeyEvent { key: Key::Command(ch), mods: Mods { cmd: true, shift, ..Mods::default() } });
    rt.frame(1.0 / 60.0);
}

#[test]
fn the_toolbar_title_is_front_matter_title_or_untitled_and_falls_back_on_raw_posts() {
    let rt = runtime("---\ntitle: \"Three days on the coast path\"\n---\n\n# Different heading\n", 0);
    assert_eq!(text_of(&rt, "title").as_deref(), Some("Three days on the coast path"));
    let rt = runtime("---\ndate: 2026-06-12\n---\n\n# Only heading\n", 0);
    assert_eq!(text_of(&rt, "title").as_deref(), Some("Untitled"));
    let rt = runtime("Just prose.", 0);
    assert_eq!(text_of(&rt, "title").as_deref(), Some("Untitled"));
    // Unreadable front matter falls back to the heading, then file name.
    let rt = runtime("---\nnot valid\n---\n\n# Fallback heading\n", 0);
    assert_eq!(text_of(&rt, "title").as_deref(), Some("Fallback heading"));
    let rt = runtime("---\nnot valid\n---\n\nJust prose.", 0);
    assert_eq!(text_of(&rt, "title").as_deref(), Some("post.md"));
}

/// Advances frames until motion settles, driving `state::page_presented` after each frame just
/// as `main.rs`'s `on_frame_drawn` hook does, and returns every `PageCmd` emitted during the slide.
fn settle_slide(rt: &mut Runtime<State>) -> Vec<rubric_app::page::PageCmd> {
    slide(rt).0
}

/// `settle_slide`, with the page element's distinct x on each frame of the slide.
fn slide(rt: &mut Runtime<State>) -> (Vec<rubric_app::page::PageCmd>, Vec<i32>) {
    let mut cmds = Vec::new();
    let mut xs: Vec<i32> = Vec::new();
    for _ in 0..180 {
        let more = rt.frame(1.0 / 60.0);
        if let Some(slide) = rt.state.view_slide.get()
            && let Some((rect, _)) = rt.presented("page")
        {
            let held = slide.holds_under();
            if xs.last() != Some(&(rect[0].round() as i32)) {
                xs.push(rect[0].round() as i32);
            }
            if let Some(cmd) = rubric_app::state::page_presented(&rt.state, rect, rt.window_scale()) {
                cmds.push(cmd);
            }
            if held && rt.state.view_slide.get().is_none() {
                rt.update(|_, tx| tx.instant());
                rt.frame(1.0 / 60.0);
            }
        }
        if !more && rt.state.view_slide.get().is_none() {
            break;
        }
    }
    (cmds, xs)
}

/// The page's size last sent, in device pixels.
fn page_size(rt: &Runtime<State>) -> (u32, u32) {
    rt.state.page_size.get().expect("a page size was sent")
}

#[test]
fn ctrl_2_hides_the_page_and_ctrl_1_and_both_panes_reset_the_split_to_half() {
    let mut rt = runtime("# Walk\n\nBody.", 0);
    rt.frame(1.0 / 60.0);
    let half = page_size(&rt);
    // Drag the divider to a custom split first.
    let (dx, dy) = rt.find("divider").unwrap();
    rt.pointer_down(dx, dy);
    rt.frame(1.0 / 60.0);
    rt.pointer_move(dx - 120.0, dy);
    rt.frame(1.0 / 60.0);
    rt.pointer_up(dx - 120.0, dy);
    rt.frame(1.0 / 60.0);
    let custom = rt.state.split;
    assert!((custom - 0.5).abs() > 0.05 && custom > 0.1 && custom < 0.9, "custom split: {custom}");
    assert!(page_size(&rt).0 > half.0, "the page took the wider pane");

    // Ctrl+1 from an uneven split resets the divider to half and half.
    cmd_key(&mut rt, '1', false);
    settle_slide(&mut rt);
    assert!((rt.state.split - 0.5).abs() < 1e-4, "expected 0.5, got {}", rt.state.split);
    assert_eq!(page_size(&rt), half);
    assert!(editor_focused(&rt));

    // Drag uneven again, then Ctrl+2 (writing only) slides out and hides, keeping its size.
    let (dx, dy) = rt.find("divider").unwrap();
    rt.pointer_down(dx, dy);
    rt.frame(1.0 / 60.0);
    rt.pointer_move(dx - 120.0, dy);
    rt.frame(1.0 / 60.0);
    rt.pointer_up(dx - 120.0, dy);
    rt.frame(1.0 / 60.0);
    let uneven = page_size(&rt);
    cmd_key(&mut rt, '2', false);
    settle_slide(&mut rt);
    assert_eq!(rt.state.split, 1.0);
    assert!(!rubric_app::state::page_shown(&rt.state), "hidden in writing only");
    assert_eq!(page_size(&rt), uneven, "last size kept while hidden");

    // Ctrl+1 from writing only puts the divider at half and half.
    cmd_key(&mut rt, '1', false);
    settle_slide(&mut rt);
    assert!((rt.state.split - 0.5).abs() < 1e-4, "expected 0.5, got {}", rt.state.split);
    assert!(rubric_app::state::page_shown(&rt.state));
    assert_eq!(page_size(&rt), half);
    assert!(editor_focused(&rt));

    // View popover's "Both panes" from an uneven split also puts the divider at half and half.
    let (dx, dy) = rt.find("divider").unwrap();
    rt.pointer_down(dx, dy);
    rt.frame(1.0 / 60.0);
    rt.pointer_move(dx + 140.0, dy);
    rt.frame(1.0 / 60.0);
    rt.pointer_up(dx + 140.0, dy);
    rt.frame(1.0 / 60.0);
    assert!(rt.state.split > 0.6);
    let (vx, vy) = rt.find("toolbar-view").unwrap();
    rt.pointer_down(vx, vy);
    rt.pointer_up(vx, vy);
    settle(&mut rt);
    let (bx, by) = rt.find("row-view-both").unwrap();
    rt.pointer_down(bx, by);
    rt.pointer_up(bx, by);
    settle_slide(&mut rt);
    assert!((rt.state.split - 0.5).abs() < 1e-4, "View Both panes expected 0.5, got {}", rt.state.split);
    assert_eq!(page_size(&rt), half);

    // Ctrl+3: page only, then Ctrl+1 resets to half and half and refocuses editor.
    cmd_key(&mut rt, '3', false);
    settle_slide(&mut rt);
    assert_eq!(rt.state.split, 0.0);
    cmd_key(&mut rt, '1', false);
    settle_slide(&mut rt);
    assert!((rt.state.split - 0.5).abs() < 1e-4);
    assert!(editor_focused(&rt));
}

#[test]
fn view_switches_glide_writing_and_page_together_and_size_the_page_only_at_the_ends() {
    use rubric_app::page::PageCmd;
    let mut rt = runtime("# Walk\n\nBody.", 0);
    rt.frame(1.0 / 60.0);
    let half = page_size(&rt);
    assert_eq!(half, (497, 660));
    let page_x = |rt: &Runtime<State>| rt.presented("page").unwrap().0[0];

    // 1. Both -> Writing only (Ctrl+2): writing glides right, page slides out to the right
    //    keeping its size (497) and tracking divider with zero gap on every frame.
    rt.key(KeyEvent { key: Key::Command('2'), mods: Mods { cmd: true, ..Mods::default() } });
    let mut xs = Vec::new();
    for _ in 0..120 {
        let more = rt.frame(1.0 / 60.0);
        let div = rt.presented("divider").unwrap().0;
        let pg = rt.presented("page").unwrap().0;
        assert!((div[0] + div[2] - pg[0]).abs() < 1.0, "gap during Ctrl+2: div={div:?} page={pg:?}");
        if rt.state.view_slide.get().is_some() {
            assert!(rubric_app::state::page_shown(&rt.state), "drawn while it slides out");
            assert_eq!(rubric_app::state::page_presented(&rt.state, pg, 1.0), None, "no size while leaving");
            xs.push(pg[0].round() as i32);
        }
        if !more && rt.state.view_slide.get().is_none() {
            break;
        }
    }
    xs.dedup();
    assert!(xs.len() >= 5, "expected a smooth multi-frame slide on Ctrl+2, got {xs:?}");
    assert!(!rubric_app::state::page_shown(&rt.state), "hidden at rest");
    assert_eq!(page_size(&rt), (497, 660), "keeps its size while hidden");

    // 2. Writing only -> Both (Ctrl+1): page slides in from the right to x=503 at width 497.
    rt.key(KeyEvent { key: Key::Command('1'), mods: Mods { cmd: true, ..Mods::default() } });
    let mut xs = Vec::new();
    for _ in 0..120 {
        let more = rt.frame(1.0 / 60.0);
        let div = rt.presented("divider").unwrap().0;
        let pg = rt.presented("page").unwrap().0;
        assert!((div[0] + div[2] - pg[0]).abs() < 1.0, "gap during Ctrl+1: div={div:?} page={pg:?}");
        if rt.state.view_slide.get().is_some() {
            assert_eq!(rubric_app::state::page_presented(&rt.state, pg, 1.0), None, "same size in and at rest");
            xs.push(pg[0].round() as i32);
        }
        if !more && rt.state.view_slide.get().is_none() {
            break;
        }
    }
    xs.dedup();
    assert!(xs.len() >= 5, "expected a smooth multi-frame slide on Ctrl+1, got {xs:?}");
    assert_eq!(page_size(&rt), half);
    assert_eq!(page_x(&rt), 503.0);

    // 3. Both -> Page only (Ctrl+3): growing (497 -> 994) sizes the page ONCE at the start;
    //    writing stays at 497 underneath while the page slides left 503 -> 6, then drops to 0.
    rt.key(KeyEvent { key: Key::Command('3'), mods: Mods { cmd: true, ..Mods::default() } });
    let mut xs = Vec::new();
    for i in 0..120 {
        let more = rt.frame(1.0 / 60.0);
        let pg = rt.presented("page").unwrap().0;
        if let Some(slide) = rt.state.view_slide.get() {
            if i == 0 {
                assert_eq!(page_size(&rt), (994, 660), "the larger size set once at the start of Ctrl+3");
            }
            let wp = rt.presented("writing-pane").unwrap().0;
            assert!((wp[2] - 497.0).abs() < 1.0, "writing stays at 497 underneath during Ctrl+3: {wp:?}");
            let held = slide.holds_under();
            assert_eq!(rubric_app::state::page_presented(&rt.state, pg, 1.0), None, "no size again during Ctrl+3");
            xs.push(pg[0].round() as i32);
            if held && rt.state.view_slide.get().is_none() {
                rt.update(|_, tx| tx.instant());
                rt.frame(1.0 / 60.0);
            }
        }
        if !more && rt.state.view_slide.get().is_none() {
            break;
        }
    }
    xs.dedup();
    assert!(xs.len() >= 5, "expected a smooth multi-frame slide on Ctrl+3, got {xs:?}");
    assert_eq!(page_size(&rt), (994, 660));
    assert_eq!(page_x(&rt), 6.0);
    assert_eq!(rt.presented("writing-pane").unwrap().0[2], 0.0, "writing unmounted to 0 at rest");
    assert_eq!(rt.presented("divider").unwrap().0[0], 0.0, "divider at left edge at rest");

    // 4. Page only -> Both (Ctrl+1): shrinking (994 -> 497) lays writing out at final 497 from
    //    Frame 0, slides the page right 6 -> 503 at the larger size, and sizes it ONCE at rest.
    rt.key(KeyEvent { key: Key::Command('1'), mods: Mods { cmd: true, ..Mods::default() } });
    let mut cmds = Vec::new();
    let mut xs = Vec::new();
    for _ in 0..120 {
        let more = rt.frame(1.0 / 60.0);
        let wp = rt.presented("writing-pane").unwrap().0;
        assert!((wp[2] - 497.0).abs() < 1.0, "writing already at final 497 from Frame 0: {wp:?}");
        let pg = rt.presented("page").unwrap().0;
        if rt.state.view_slide.get().is_some() {
            assert_eq!(page_size(&rt).0, 994, "keeps the larger width while sliding right");
            xs.push(pg[0].round() as i32);
            cmds.extend(rubric_app::state::page_presented(&rt.state, pg, 1.0));
        }
        if !more && rt.state.view_slide.get().is_none() {
            break;
        }
    }
    xs.dedup();
    assert!(xs.len() >= 5, "expected a multi-frame slide on Ctrl+3->Ctrl+1, got {xs:?}");
    assert_eq!(cmds, vec![PageCmd::Size { w: 497, h: 660 }], "sized once at rest");
    assert_eq!(page_size(&rt), half);
    assert_eq!(page_x(&rt), 503.0);

    // 5. Page only -> Writing only (Ctrl+3 -> Ctrl+2): writing at final 994 from Frame 0, page
    //    slides right at 994 with no size sent; Writing only -> Page only (Ctrl+2 -> Ctrl+3):
    //    writing stays at 994 underneath while the page slides left 1000 -> 6.
    cmd_key(&mut rt, '3', false);
    settle_slide(&mut rt);
    rt.key(KeyEvent { key: Key::Command('2'), mods: Mods { cmd: true, ..Mods::default() } });
    rt.frame(1.0 / 60.0);
    assert!((rt.presented("writing-pane").unwrap().0[2] - 994.0).abs() < 1.0, "Ctrl+3->Ctrl+2 writing at 994 from Frame 0");
    let cmds = settle_slide(&mut rt);
    assert!(cmds.is_empty(), "Ctrl+3->Ctrl+2 sends no size: {cmds:?}");
    assert_eq!(page_size(&rt).0, 994);

    rt.key(KeyEvent { key: Key::Command('3'), mods: Mods { cmd: true, ..Mods::default() } });
    rt.frame(1.0 / 60.0);
    assert!((rt.presented("writing-pane").unwrap().0[2] - 994.0).abs() < 1.0, "Ctrl+2->Ctrl+3 keeps writing at 994 underneath");
    let cmds = settle_slide(&mut rt);
    assert!(cmds.is_empty(), "Ctrl+2->Ctrl+3 already 994 sends no size: {cmds:?}");
    assert_eq!(page_size(&rt), (994, 660));
    assert_eq!(page_x(&rt), 6.0);
    assert_eq!(rt.presented("writing-pane").unwrap().0[2], 0.0);
}

#[test]
fn views_panes_are_words_in_order_and_each_pane_key_keeps_its_pane() {
    use rubric_app::toolbar::{PageWidth, Panes, panes};
    let mut rt = runtime("# Walk\n\nBody.", 0);
    rt.frame(1.0 / 60.0);
    click(&mut rt, "toolbar-view");
    // Writing | Both | Page, left to right; each a button by its word, with no tip.
    let x = |rt: &Runtime<State>, k: &str| rect_of(rt, k)[0];
    assert!(x(&rt, "row-view-write") < x(&rt, "row-view-both") && x(&rt, "row-view-both") < x(&rt, "row-view-page"));
    for name in ["Writing", "Both", "Page", "Desktop", "Phone"] {
        assert!(named(&rt, name).is_some(), "{name} is a button");
    }
    // Each segment shows its pane.
    for (key, want) in [("row-view-write", Panes::Write), ("row-view-page", Panes::Page), ("row-view-both", Panes::Both)] {
        click(&mut rt, key);
        settle_slide(&mut rt);
        assert_eq!(panes(&rt.state), want, "{key}");
    }
    // The pane keys keep their panes whatever the order on screen.
    for (ch, want) in [('2', Panes::Write), ('3', Panes::Page), ('1', Panes::Both)] {
        cmd_key(&mut rt, ch, false);
        settle_slide(&mut rt);
        assert_eq!(panes(&rt.state), want, "Ctrl+{ch}");
    }
    press_named(&mut rt, "Phone");
    assert_eq!(rt.state.page_width, PageWidth::Phone);
    press(&mut rt, Key::Escape);

    // With the divider moved, Return on the panes' row (where View opens) puts it back at half.
    rt.update(|s, _| s.split = 0.64);
    click(&mut rt, "toolbar-view");
    press(&mut rt, Key::Enter);
    settle_slide(&mut rt);
    assert!((rt.state.split - 0.5).abs() < 1e-4, "split {}", rt.state.split);
}

#[test]
fn a_zooms_reset_shows_only_away_from_100_and_page_zoom_steps_down_through_fit_and_back() {
    use rubric_app::toolbar::PageZoom;
    let mut rt = runtime("# Walk\n\nBody.", 0);
    rt.frame(1.0 / 60.0);
    click(&mut rt, "toolbar-view");
    assert!(rt.find("row-view-page-zoom-reset").is_none(), "no reset at 100%");
    let mut down = Vec::new();
    while rubric_app::toolbar::PageZoom::can_dec(rt.state.page_zoom) {
        click(&mut rt, "row-view-page-zoom-dec");
        down.push(rt.state.page_zoom);
    }
    assert_eq!(down, [PageZoom::Fit, PageZoom::Percent(50), PageZoom::Percent(33), PageZoom::Percent(25)]);
    assert!(rt.find("row-view-page-zoom-reset").is_some(), "a reset away from 100%");
    let mut up = Vec::new();
    while rt.state.page_zoom != PageZoom::Percent(100) {
        click(&mut rt, "row-view-page-zoom-inc");
        up.push(rt.state.page_zoom);
    }
    assert_eq!(up, [PageZoom::Percent(33), PageZoom::Percent(50), PageZoom::Fit, PageZoom::Percent(100)]);
    // The reset takes it back to 100% in one press and goes.
    click(&mut rt, "row-view-writing-zoom-inc");
    assert_eq!(rt.state.writing_zoom, 110);
    click(&mut rt, "row-view-writing-zoom-reset");
    assert_eq!(rt.state.writing_zoom, 100);
    assert!(rt.find("row-view-writing-zoom-reset").is_none());
}

#[test]
fn the_view_popover_opens_from_the_button_ticks_the_shown_pane_and_changes_the_split() {
    let mut rt = runtime("# Walk\n\nBody.", 0);
    rt.frame(1.0 / 60.0);
    let btn = rect_of(&rt, "toolbar-view");
    let (bx, by) = rt.find("toolbar-view").unwrap();
    rt.pointer_down(bx, by);
    rt.pointer_up(bx, by);
    settle(&mut rt);

    assert!(rubric_app::toolbar::view_open(&rt.state));
    let pop = rect_of(&rt, "panel-0");
    assert!((pop[0] - btn[0]).abs() < 1.0, "hung from button x: {pop:?} vs {btn:?}");
    assert!((pop[1] - (rubric_app::TITLE + 4.0)).abs() < 1.0, "hung under toolbar: {pop:?}");
    let checked = |rt: &Runtime<State>, id: &str| {
        rt.state.panels[0].rows.iter().any(|r| matches!(r, rubric_app::panel::Row::Icons { choices, on, .. } if choices[*on].id == id))
    };
    assert!(checked(&rt, "both") && !checked(&rt, "write") && !checked(&rt, "page"));

    // Choosing "Writing only" sets split to 1.0, ticks it at once and leaves the popover open.
    let (wx, wy) = rt.find("row-view-write").unwrap();
    rt.pointer_down(wx, wy);
    rt.pointer_up(wx, wy);
    rt.frame(1.0 / 60.0);
    assert!(rubric_app::toolbar::view_open(&rt.state));
    assert_eq!(rt.state.split, 1.0);
    assert!(checked(&rt, "write") && !checked(&rt, "both"));

    // The View button closes it; reopened, "Writing only" is ticked; Esc closes it.
    rt.pointer_down(bx, by);
    rt.pointer_up(bx, by);
    rt.frame(1.0 / 60.0);
    assert!(!rubric_app::toolbar::view_open(&rt.state));
    rt.pointer_down(bx, by);
    rt.pointer_up(bx, by);
    rt.frame(1.0 / 60.0);
    assert!(checked(&rt, "write") && !checked(&rt, "both"));
    press(&mut rt, Key::Escape);
    assert!(!rubric_app::toolbar::view_open(&rt.state));

    // Reopen and press elsewhere: scrim closes it.
    rt.pointer_down(bx, by);
    rt.pointer_up(bx, by);
    rt.frame(1.0 / 60.0);
    assert!(rubric_app::toolbar::view_open(&rt.state));
    rt.pointer_down(600.0, 300.0);
    rt.pointer_up(600.0, 300.0);
    rt.frame(1.0 / 60.0);
    assert!(!rubric_app::toolbar::view_open(&rt.state));
}

#[test]
fn in_page_only_view_the_page_gives_way_to_the_view_popover_and_returns_when_closed() {
    let mut rt = runtime("# Walk\n\nBody.", 0);
    rt.frame(1.0 / 60.0);

    // All four toolbar tips sit inside the toolbar beside their control (right for left controls,
    // left for right controls), never beneath the toolbar over the page.
    for (key, prefix, right_side) in [
        ("toolbar-drawer", "Posts and pages", true),
        ("toolbar-view", "View", true),
        ("toolbar-open", "Open in browser", false),
        ("toolbar-close", "Close window", false),
    ] {
        let btn = rect_of(&rt, key);
        let (x, y) = rt.find(key).unwrap();
        rt.pointer_move(x, y);
        rt.frame(1.0 / 60.0);
        rt.frame(0.5);
        let (tip_text, tip_rect) = shown_tip(&rt).unwrap_or_else(|| panic!("no tooltip for {key}"));
        assert!(tip_text.starts_with(prefix), "{key}: got {tip_text:?}");
        if key == "toolbar-drawer" {
            assert_eq!(rt.state.toolbar_hover, Some(rubric_app::toolbar::Hover::Drawer), "drawer button fills on hover");
        }
        assert!(tip_rect[1] >= 0.0 && tip_rect[1] + tip_rect[3] <= rubric_app::TITLE + 0.5, "{key}: tip {tip_rect:?} left the toolbar");
        if right_side {
            assert!(tip_rect[0] >= btn[0] + btn[2], "{key}: tip {tip_rect:?} not right of {btn:?}");
        } else {
            assert!(tip_rect[0] + tip_rect[2] <= btn[0] + 0.5, "{key}: tip {tip_rect:?} not left of {btn:?}");
        }
    }

    // Page only: toolbar tips still show inside the toolbar; page rests right after the divider.
    cmd_key(&mut rt, '3', false);
    settle_slide(&mut rt);
    assert_eq!(rt.state.split, 0.0);
    let (dx, dy) = rt.find("toolbar-drawer").unwrap();
    rt.pointer_move(dx, dy);
    rt.frame(1.0 / 60.0);
    rt.frame(0.5);
    assert!(shown_tip(&rt).is_some_and(|(t, r)| t.starts_with("Posts and pages") && r[1] + r[3] <= rubric_app::TITLE + 0.5));
    let resting = rect_of(&rt, "page");
    assert_eq!(resting[0], rubric_app::DIVIDER);

    // Open View popover: page gives way so its left edge is at 300 points (and right of popover),
    // and the yielded column is filled in the pane's color from x=0 to x=300.
    let (bx, by) = rt.find("toolbar-view").unwrap();
    rt.pointer_down(bx, by);
    rt.pointer_up(bx, by);
    settle(&mut rt);
    let pop = rect_of(&rt, "panel-0");
    let cover = rect_of(&rt, "page-cover");
    let shifted = rect_of(&rt, "page");
    assert_eq!(cover[0], 0.0, "yielded column starts at left edge in page-only view");
    assert!((cover[2] - 300.0).abs() < 0.5, "yielded column width {} != 300.0", cover[2]);
    assert_eq!(fill_of(&rt, "page-cover"), rt.state.look.palette.pane, "yielded column uses pane color");
    assert!((shifted[0] - 300.0).abs() < 0.5, "page left {} != 300.0", shifted[0]);
    assert!(shifted[0] >= pop[0] + pop[2], "page left {} < popover right {}", shifted[0], pop[0] + pop[2]);
    assert_eq!(page_size(&rt).0, 700, "the page took the narrower pane");

    // Close with Esc: page goes back to its resting edge.
    press(&mut rt, Key::Escape);
    settle(&mut rt);
    assert_eq!(rt.state.left_cover, 0.0);
    assert_eq!(rect_of(&rt, "page")[0], resting[0]);
}

#[test]
fn at_760_wide_open_in_browser_moves_to_view_popover_and_title_does_not_cross_any_button() {
    let long_title = "---\ntitle: A very long post title about walking the entire coast path from north to south in the rain\n---\n\nBody.";
    let mut rt = runtime_sized(long_title, 0, (760.0, 700.0));
    rt.frame(1.0 / 60.0);
    assert!(rt.find("toolbar-open").is_none(), "Open in browser is not drawn in the row at 760 wide");
    let left_group = rect_of(&rt, "toolbar-left");
    let title_group = rect_of(&rt, "title-group");
    let right_group = rect_of(&rt, "toolbar-right");
    assert!(title_group[0] >= left_group[0] + left_group[2], "title {title_group:?} crosses left buttons {left_group:?}");
    assert!(title_group[0] + title_group[2] <= right_group[0] + 0.5, "title {title_group:?} crosses right buttons {right_group:?}");

    // With a serving address and page path, Open in browser is the View panel's last item under
    // a hairline, and choosing it opens the URL and closes the popover.
    let uri = rt.state.uri.clone();
    tell(&mut rt, Incoming::Notification { method: "rubric/serving".into(), params: json!({ "url": "http://127.0.0.1:1415/" }) });
    tell(&mut rt, Incoming::Notification { method: "rubric/page".into(), params: json!({ "uri": uri, "url": "/posts/coast/" }) });
    rt.frame(1.0 / 60.0);

    let (vx, vy) = rt.find("toolbar-view").unwrap();
    rt.pointer_down(vx, vy);
    rt.pointer_up(vx, vy);
    settle(&mut rt);
    let rows = &rt.state.panels[0].rows;
    let last_sep = rows.iter().rposition(|r| matches!(r, rubric_app::panel::Row::Sep)).unwrap();
    let under: Vec<_> = rows[last_sep + 1..].iter().filter_map(|r| r.id()).collect();
    assert!(under.contains(&"open"), "Open in browser is under the last hairline: {under:?}");

    let (ox, oy) = rt.find("row-view-open").unwrap();
    rt.pointer_down(ox, oy);
    rt.pointer_up(ox, oy);
    rt.frame(1.0 / 60.0);
    assert!(!rubric_app::toolbar::view_open(&rt.state));
    assert_eq!(rt.take_url_requests(), vec!["http://127.0.0.1:1415/posts/coast/"]);

    // And Ctrl+Shift+B still opens the page with the popover closed.
    cmd_key(&mut rt, 'b', true);
    assert_eq!(rt.take_url_requests(), vec!["http://127.0.0.1:1415/posts/coast/"]);
}

#[test]
fn open_in_browser_asks_to_open_only_when_an_address_is_known() {
    let mut rt = runtime("# Walk\n", 0);
    rt.frame(1.0 / 60.0);
    assert!(rt.find("toolbar-open").is_some());

    // Without a server address: neither Ctrl+Shift+B nor clicking the button opens anything.
    cmd_key(&mut rt, 'b', true);
    assert!(rt.take_url_requests().is_empty());
    let (ox, oy) = rt.find("toolbar-open").unwrap();
    rt.pointer_down(ox, oy);
    rt.pointer_up(ox, oy);
    rt.frame(1.0 / 60.0);
    assert!(rt.take_url_requests().is_empty());

    // With rubric/serving and rubric/page: both Ctrl+Shift+B and the button ask to open the post's URL.
    let uri = rt.state.uri.clone();
    tell(&mut rt, Incoming::Notification { method: "rubric/serving".into(), params: json!({ "url": "http://127.0.0.1:1415/" }) });
    tell(&mut rt, Incoming::Notification { method: "rubric/page".into(), params: json!({ "uri": uri, "url": "/posts/long/" }) });
    rt.frame(1.0 / 60.0);

    cmd_key(&mut rt, 'b', true);
    assert_eq!(rt.take_url_requests(), vec!["http://127.0.0.1:1415/posts/long/"]);

    rt.pointer_down(ox, oy);
    rt.pointer_up(ox, oy);
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.take_url_requests(), vec!["http://127.0.0.1:1415/posts/long/"]);
}

#[cfg(target_os = "linux")]
#[test]
fn close_button_asks_window_to_close_and_edges_resize_without_blocking_controls() {
    use rune::{ResizeEdge, Shell};
    let mut rt = runtime("# Walk\n", 0);
    rt.frame(1.0 / 60.0);

    // Edge and corner resize strips emit their ResizeEdge.
    for (x, y, want) in [
        (1.0, 1.0, ResizeEdge::NorthWest),
        (500.0, 1.0, ResizeEdge::North),
        (999.0, 1.0, ResizeEdge::NorthEast),
        (1.0, 300.0, ResizeEdge::West),
        (999.0, 300.0, ResizeEdge::East),
        (1.0, 699.0, ResizeEdge::SouthWest),
        (500.0, 699.0, ResizeEdge::South),
        (999.0, 699.0, ResizeEdge::SouthEast),
    ] {
        rt.pointer_down(x, y);
        assert_eq!(rt.take_resize_action(), Some(want), "at ({x}, {y})");
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
    }

    // Pressing the close button requests Shell::Close and no resize.
    let (cx, cy) = rt.find("toolbar-close").unwrap();
    rt.pointer_down(cx, cy);
    assert_eq!(rt.take_resize_action(), None);
    rt.pointer_up(cx, cy);
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.shell_request, Some(Shell::Close));
}

#[test]
fn ctrl_w_asks_the_window_to_close() {
    let mut rt = runtime("# Walk\n", 0);
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.shell_request, None);
    cmd_key(&mut rt, 'w', false);
    assert_eq!(rt.shell_request, Some(rune::Shell::Close));

    // Also works in page-only view when the writing field has no focus.
    let mut rt = runtime("# Walk\n", 0);
    cmd_key(&mut rt, '3', false);
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.split, 0.0);
    cmd_key(&mut rt, 'w', false);
    assert_eq!(rt.shell_request, Some(rune::Shell::Close));
}

#[test]
fn keys_forwarded_via_send_key_type_and_switch_panes_and_app_press_takes_keys_back_from_page() {
    let mut rt = runtime("hello ", 6);
    rt.frame(1.0 / 60.0);

    // Forwarded typing via Tx::send_key lands in the writing.
    for ch in "world".chars() {
        rt.update(move |_, tx| {
            tx.send_key(KeyEvent { key: Key::Text(ch.to_string()), mods: Mods::default() });
        });
        rt.frame(1.0 / 60.0);
    }
    assert_eq!(rt.state.edit.text, "hello world");

    // In page-only view, a forwarded Ctrl+1 restores both panes and refocuses the writing.
    cmd_key(&mut rt, '3', false);
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.split, 0.0);
    rt.update(|_, tx| {
        tx.send_key(KeyEvent { key: Key::Command('1'), mods: Mods { cmd: true, ctrl: true, ..Mods::default() } });
    });
    rt.frame(1.0 / 60.0);
    assert!((rt.state.split - 0.5).abs() < 1e-4);
    assert!(editor_focused(&rt));

    // A press inside the page hands it keys; clicking in the editor or toolbar takes them back.
    rt.update(|s, _| rubric_app::state::page_pressed(s));
    assert!(rt.state.page_has_keys);
    let (ex, ey) = rt.find("editor").unwrap();
    rt.pointer_down(ex, ey);
    rt.pointer_up(ex, ey);
    rt.frame(1.0 / 60.0);
    assert!(!rt.state.page_has_keys, "press in editor takes keys back from the page");

    rt.update(|s, _| rubric_app::state::page_pressed(s));
    assert!(rt.state.page_has_keys);
    let (vx, vy) = rt.find("toolbar-view").unwrap();
    rt.pointer_down(vx, vy);
    rt.pointer_up(vx, vy);
    rt.frame(1.0 / 60.0);
    assert!(!rt.state.page_has_keys, "press on toolbar takes keys back from the page");
}

// Sitting 2: autosave, failed save status, save on close, and folder startup.

fn temp_runtime(name: &str, text: &str, caret: usize) -> (Runtime<State>, PathBuf, PathBuf) {
    let dir = std::env::temp_dir().join(format!("rubric-app-s2-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("post.md");
    std::fs::write(&path, text).unwrap();
    let mut s = State::open(path.clone(), text.into());
    s.edit.set_caret(caret);
    s.width = 1000.0;
    s.height = 700.0;
    let mut rt = Runtime::with_text(s, rubric_app::view, (1000.0, 700.0), Env::new(false, 1.0), rubric_app::fonts::text_system());
    rt.poll = Some(rubric_app::state::poll);
    rt.on_key = Some(rubric_app::editor::window_key);
    rt.frame(0.0);
    (rt, dir, path)
}

#[test]
fn autosave_writes_after_one_second_and_a_second_change_resets_the_timer() {
    use rubric_app::state::{SaveState, save_state};
    let (mut rt, dir, path) = temp_runtime("autosave", "# Walk\n\nStart", 13);
    assert_eq!(save_state(&rt.state), SaveState::Saved);

    // First edit: not written before 1 s.
    rt.ime(Ime::Commit(" one".into()));
    rt.frame(1.0 / 60.0);
    assert_eq!(save_state(&rt.state), SaveState::Edited);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "# Walk\n\nStart");

    rt.frame(0.6);
    assert_eq!(save_state(&rt.state), SaveState::Edited);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "# Walk\n\nStart", "not written at 0.6 s");

    // Second edit before 1 s moves the write deadline forward by another second.
    rt.ime(Ime::Commit(" two".into()));
    rt.frame(1.0 / 60.0);
    rt.frame(0.6);
    assert_eq!(save_state(&rt.state), SaveState::Edited);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "# Walk\n\nStart", "still not written 0.6 s after second edit");

    // Past 1 s from the second edit: written, toolbar returns to Saved, no timer left.
    rt.frame(0.5);
    assert_eq!(save_state(&rt.state), SaveState::Saved);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "# Walk\n\nStart one two");
    assert_eq!(rt.state.save_due, None);
    assert!(!rt.state.save_arm);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_status_lines_retry_is_an_icon_whose_tip_is_its_name_and_stays_off_the_page() {
    use rubric_app::state::{SaveState, save_state};
    use rubric_app::toolbar::{Shortcut, chord};
    let dir = std::env::temp_dir().join(format!("rubric-app-s10-retry-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let missing = dir.join("missing");
    let path = missing.join("post.md");
    let mut s = State::open(path.clone(), "# Walk\n\nWords.\n".into());
    s.edit.set_caret(8);
    s.width = 1000.0;
    s.height = 700.0;
    let mut rt = Runtime::with_text(s, rubric_app::view, (1000.0, 700.0), Env::new(false, 1.0), rubric_app::fonts::text_system());
    rt.poll = Some(rubric_app::state::poll);
    rt.on_key = Some(rubric_app::editor::window_key);
    rt.frame(0.0);
    rt.ime(Ime::Commit("!".into()));
    rt.frame(1.0 / 60.0);
    rt.frame(1.1);
    assert_eq!(save_state(&rt.state), SaveState::Failed);
    for page_only in [false, true] {
        if page_only {
            cmd_key(&mut rt, '3', false);
            settle_slide(&mut rt);
        }
        let retry = rt.elements().into_iter().find(|e| e.role == "button" && e.label.as_deref() == Some("Retry")).expect("Retry");
        assert!(retry.rect[2] <= 30.0, "an icon, not a word: {:?}", retry.rect);
        let (words, tip) = tip_of(&mut rt, "Retry", [0.0, 0.0, 1000.0, 700.0]);
        assert!(!words.contains(&chord(Shortcut::Save).label()), "a tip shows no key: {words:?}");
        let page = rect_of(&rt, "page");
        assert!(!overlaps(tip, page), "page only {page_only}: the tip {tip:?} is clear of the page {page:?}");
    }
    std::fs::create_dir_all(&missing).unwrap();
    press_named(&mut rt, "Retry");
    assert_eq!(save_state(&rt.state), SaveState::Saved);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_failed_save_shows_status_overrides_new_line_and_retry_clears_both() {
    use rubric_app::state::{SaveState, save_state};
    let dir = std::env::temp_dir().join(format!("rubric-app-s2-fail-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let missing_dir = dir.join("missing");
    let path = missing_dir.join("post.md");
    let initial = "# Walk\n\n::: new: a tide clock\n:::\n";
    let mut s = State::open(path.clone(), initial.into());
    let line_end = initial.find("clock").unwrap() + 5;
    s.edit.set_caret(line_end);
    s.width = 1000.0;
    s.height = 700.0;
    let mut rt = Runtime::with_text(s, rubric_app::view, (1000.0, 700.0), Env::new(false, 1.0), rubric_app::fonts::text_system());
    rt.poll = Some(rubric_app::state::poll);
    rt.on_key = Some(rubric_app::editor::window_key);
    rt.frame(0.0);

    // Caret is on a `new:` line, so its draft status shows first.
    let draft_line = rubric_app::draft::line(&rt.state).expect("new: line status");
    assert_eq!(draft_line.tone, rubric_app::draft::Tone::Dim);
    assert!(rt.find("status-action").is_some());

    // Edit and wait past 1 s: save fails because the folder does not exist.
    rt.ime(Ime::Commit("!".into()));
    rt.frame(1.0 / 60.0);
    rt.frame(1.1);
    assert_eq!(save_state(&rt.state), SaveState::Failed);
    assert!(rt.state.save_error.is_some());

    // The `new:` line's status gives way to the failed save status with Retry (Ctrl+S).
    let fail_line = rubric_app::draft::line(&rt.state).expect("failed save status");
    assert_eq!(fail_line.tone, rubric_app::draft::Tone::Warn);
    assert_eq!(fail_line.actions.len(), 1);
    let (_, chord) = &fail_line.actions[0];
    assert_eq!(*chord, Some(rubric_app::toolbar::chord(rubric_app::toolbar::Shortcut::Save)));
    assert!(rt.find("status-action").is_some());

    // In page-only view, the failed save status takes a 34-point strip at the window's foot and
    // the page yields 34 points at the bottom.
    cmd_key(&mut rt, '3', false);
    settle_slide(&mut rt);
    let status_rect = rect_of(&rt, "status");
    let page_rect = rect_of(&rt, "page");
    assert!((status_rect[2] - 1000.0).abs() < 1.0, "wide status strip: {status_rect:?}");
    assert!((status_rect[3] - rubric_app::STATUS).abs() < 1.0);
    assert!((page_rect[1] + page_rect[3] - status_rect[1]).abs() < 1.0, "page yields foot strip: {page_rect:?} vs {status_rect:?}");
    cmd_key(&mut rt, '1', false);
    settle_slide(&mut rt);

    // Make the folder exist, then click Retry: file writes, failed state clears, and `new:` line
    // status returns.
    std::fs::create_dir_all(&missing_dir).unwrap();
    let (ax, ay) = rt.find("status-action").unwrap();
    rt.pointer_down(ax, ay);
    rt.pointer_up(ax, ay);
    rt.frame(1.0 / 60.0);
    assert_eq!(save_state(&rt.state), SaveState::Saved);
    assert!(rt.state.save_error.is_none());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "# Walk\n\n::: new: a tide clock!\n:::\n");
    let after = rubric_app::draft::line(&rt.state).expect("new: line status returns");
    assert_eq!(after.tone, rubric_app::draft::Tone::Dim);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn closing_says_rubric_leave_after_the_last_save_and_before_the_connection_ends() {
    let (mut rt, dir, path) = temp_runtime("close-leave", "# Walk\n\nBefore", 14);
    let (client, sent) = rubric_app::lsp::Client::recording();
    rubric_app::state::connected(&mut rt.state, client);
    while sent.try_recv().is_ok() {}
    rt.ime(Ime::Commit(" after".into()));
    rt.frame(1.0 / 60.0);
    while sent.try_recv().is_ok() {}
    rubric_app::state::shut(&mut rt.state);
    // Saved before the leave is said: the recorder has no clock, so the file is checked first.
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "# Walk\n\nBefore after");
    let methods: Vec<String> = sent.try_iter().filter_map(|m| m["method"].as_str().map(str::to_string)).collect();
    let at = |m: &str| methods.iter().position(|x| x == m).unwrap_or_else(|| panic!("{m} sent: {methods:?}"));
    assert!(at("textDocument/didClose") < at("rubric/leave"));
    assert!(at("rubric/leave") < at("shutdown"));
    assert!(at("rubric/leave") < at("exit"));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn closing_saves_unsaved_writing_and_folder_startup_opens_newest_post_or_home() {
    let (mut rt, dir, path) = temp_runtime("close", "# Walk\n\nBefore", 14);
    rt.ime(Ime::Commit(" after".into()));
    rt.frame(1.0 / 60.0);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "# Walk\n\nBefore");
    rubric_app::state::shut(&mut rt.state);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "# Walk\n\nBefore after");
    std::fs::remove_dir_all(&dir).unwrap();

    // Folder startup: asks `rubric/pages` on connect, then opens the first post; with no posts,
    // opens the home page.
    let site = std::env::temp_dir().join(format!("rubric-app-s2-folder-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&site);
    std::fs::create_dir_all(site.join("pages/posts")).unwrap();
    let home = site.join("pages/_index.md");
    let newest = site.join("pages/posts/new.md");
    std::fs::write(&home, "---\ntitle: Harbour\n---\nHome.\n").unwrap();
    std::fs::write(&newest, "---\ntitle: Newest post\ndate: 2026-11-20\n---\nBody.\n").unwrap();

    let (client, rx) = rubric_app::lsp::Client::recording();
    let mut s = State::open_folder(site.clone());
    rubric_app::state::connected(&mut s, client);
    let req = rx.try_recv().expect("rubric/pages request");
    assert_eq!(req["method"], "rubric/pages");
    let id = req["id"].as_i64().unwrap();
    let resp = Incoming::Response {
        id,
        result: Ok(json!({
            "site": "Harbour",
            "pages": [
                { "uri": rubric_app::state::file_uri(&home), "kind": "home", "title": "Harbour", "draft": false },
                { "uri": rubric_app::state::file_uri(&newest), "kind": "post", "title": "Newest post", "date": "2026-11-20", "draft": false }
            ]
        })),
    };
    assert!(rubric_app::state::incoming(&mut s, resp));
    assert_eq!(s.path, newest);
    assert_eq!(s.title, "Newest post");
    assert!(!s.waiting_for_page);
    let sent: Vec<_> = std::iter::from_fn(|| rx.try_recv().ok()).collect();
    assert!(sent.iter().any(|m| m["method"] == "textDocument/didOpen" && m["params"]["textDocument"]["uri"] == rubric_app::state::file_uri(&newest)));
    assert!(sent.iter().any(|m| m["method"] == "rubric/cursor" && m["params"]["uri"] == rubric_app::state::file_uri(&newest)));

    // Without posts: opens the home page.
    let (client2, rx2) = rubric_app::lsp::Client::recording();
    let mut s2 = State::open_folder(site.clone());
    rubric_app::state::connected(&mut s2, client2);
    let req2 = rx2.try_recv().expect("rubric/pages request");
    let resp2 = Incoming::Response {
        id: req2["id"].as_i64().unwrap(),
        result: Ok(json!({
            "site": "Harbour",
            "pages": [
                { "uri": rubric_app::state::file_uri(&home), "kind": "home", "title": "Harbour", "draft": false }
            ]
        })),
    };
    assert!(rubric_app::state::incoming(&mut s2, resp2));
    assert_eq!(s2.path, home);
    assert_eq!(s2.title, "Harbour");
    std::fs::remove_dir_all(&site).unwrap();
}

// Sitting 3: the drawer, switching posts, and disk-change detection.

fn site_runtime(name: &str) -> (Runtime<State>, std::sync::mpsc::Receiver<Value>, PathBuf, PathBuf, PathBuf, PathBuf) {
    let dir = std::env::temp_dir().join(format!("rubric-app-s3-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("pages/posts")).unwrap();
    std::fs::write(dir.join("rubric.md"), "").unwrap();
    let home = dir.join("pages/_index.md");
    let first = dir.join("pages/posts/first.md");
    let second = dir.join("pages/posts/second.md");
    std::fs::write(&home, "---\ntitle: Low Tide\n---\n\nHome body.\n").unwrap();
    std::fs::write(&first, "---\ntitle: First walk\ndate: 2026-06-12\ndraft: true\n---\n\nFirst body.\n").unwrap();
    std::fs::write(&second, "---\ntitle: Second walk\ndate: 2025-11-04\n---\n\nSecond body.\n").unwrap();

    let (client, sent) = rubric_app::lsp::Client::recording();
    let mut s = State::open(first.clone(), std::fs::read_to_string(&first).unwrap());
    s.width = 1000.0;
    s.height = 700.0;
    rubric_app::state::connected(&mut s, client);
    let mut rt = Runtime::with_text(s, rubric_app::view, (1000.0, 700.0), Env::new(false, 1.0), rubric_app::fonts::text_system());
    rt.poll = Some(rubric_app::state::poll);
    rt.on_key = Some(rubric_app::editor::window_key);
    rt.frame(0.0);
    // Drain initial didOpen + rubric/cursor.
    while sent.try_recv().is_ok() {}
    (rt, sent, dir, home, first, second)
}

fn pages_reply(home: &PathBuf, first: &PathBuf, second: &PathBuf) -> Value {
    json!({
        "site": "Low Tide",
        "pages": [
            { "uri": rubric_app::state::file_uri(home), "kind": "home", "title": "Low Tide", "draft": false },
            { "uri": rubric_app::state::file_uri(first), "kind": "post", "title": "First walk", "date": "2026-06-12", "draft": true },
            { "uri": rubric_app::state::file_uri(second), "kind": "post", "title": "Second walk", "date": "2025-11-04", "draft": false }
        ]
    })
}

#[test]
fn ctrl_o_opens_drawer_asks_pages_draws_rows_in_order_and_marks_open_row() {
    let (mut rt, sent, dir, home, first, second) = site_runtime("open");

    cmd_key(&mut rt, 'o', false);
    settle(&mut rt);
    assert!(rt.state.drawer.open);
    let req = sent.try_recv().expect("Ctrl+O asks rubric/pages");
    assert_eq!(req["method"], "rubric/pages");
    let req_id = req["id"].as_i64().unwrap();

    tell(&mut rt, Incoming::Response { id: req_id, result: Ok(pages_reply(&home, &first, &second)) });
    settle(&mut rt);

    // Rows are drawn in server order (Home, then Rubric under it, First walk, Second walk), and
    // the open one has the keyboard focus and the row's fill, with no accent bar.
    let (home_at, open_at, next_at) = (row_at(&rt, "Low Tide"), row_at(&rt, "First walk"), row_at(&rt, "Second walk"));
    assert_eq!(rt.state.drawer.selected, open_at);
    let key = |i: usize| format!("drawer-row-{i}");
    let r0 = rect_of(&rt, &key(home_at));
    let r1 = rect_of(&rt, &key(open_at));
    let r2 = rect_of(&rt, &key(next_at));
    assert!(r0[1] < r1[1] && r1[1] < r2[1], "order: {r0:?} {r1:?} {r2:?}");
    let fill = |rt: &Runtime<State>, key: &str| rt.elements().into_iter().find(|e| e.key.as_deref() == Some(key)).map(|e| e.fill).unwrap();
    let hover = rt.state.look.palette.hover;
    assert_eq!(fill(&rt, &key(open_at)), hover, "the open post has the row's fill");
    assert!(fill(&rt, &key(home_at)) != hover && fill(&rt, &key(next_at)) != hover, "and it alone");
    let accent = rt.state.look.palette.accent;
    let open_key = key(open_at);
    let inside = |e: &rune::ElementInfo| e.rect[1] >= r1[1] && e.rect[1] + e.rect[3] <= r1[1] + r1[3] && e.rect[0] >= r1[0] && e.rect[0] + e.rect[2] <= r1[0] + r1[2];
    assert!(!rt.elements().iter().any(|e| inside(e) && e.fill == accent && e.key.as_deref() != Some(open_key.as_str())), "no accent bar on the open row");

    // Typing while the drawer is open does nothing to the writing.
    let before = rt.state.edit.text.clone();
    rt.key(KeyEvent { key: Key::Text("z".into()), mods: Mods::default() });
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.edit.text, before);

    // Esc closes the drawer and returns keys to the writing.
    press(&mut rt, Key::Escape);
    settle(&mut rt);
    assert!(!rt.state.drawer.open);
    assert!(editor_focused(&rt));
    rt.ime(Ime::Commit("X".into()));
    rt.frame(1.0 / 60.0);
    assert!(rt.state.edit.text.starts_with("X"), "next letter goes into writing: {:?}", rt.state.edit.text);

    // Pressing the toolbar drawer button opens it; pressing outside closes it.
    let (bx, by) = rt.find("toolbar-drawer").unwrap();
    rt.pointer_down(bx, by);
    rt.pointer_up(bx, by);
    settle(&mut rt);
    assert!(rt.state.drawer.open);
    rt.pointer_down(500.0, 300.0);
    rt.pointer_up(500.0, 300.0);
    settle(&mut rt);
    assert!(!rt.state.drawer.open);
    assert!(editor_focused(&rt));

    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn down_and_return_saves_first_switches_posts_resets_state_and_drops_stale_answers() {
    let (mut rt, sent, dir, home, first, second) = site_runtime("switch");

    // Put an unsaved edit and an in-flight request (inlineCompletion + draft) on the first post.
    rt.ime(Ime::Commit("Unsaved line.\n".into()));
    rt.frame(1.0 / 60.0);
    assert!(rt.state.version > 1);
    assert!(!std::fs::read_to_string(&first).unwrap().contains("Unsaved line."));
    let stale_draft_id = rubric_app::draft::send(
        &mut rt.state,
        "rubric/draft",
        rubric_app::draft::What::Look,
        0,
        "::: new: a clock".into(),
        json!({}),
    ).unwrap();
    rt.state.asked = Some((999_999, rt.state.version, 0));
    while sent.try_recv().is_ok() {}

    // Open drawer, feed pages, move Down to Second walk (index 2), press Return.
    cmd_key(&mut rt, 'o', false);
    settle(&mut rt);
    let req = sent.try_recv().expect("rubric/pages");
    tell(&mut rt, Incoming::Response { id: req["id"].as_i64().unwrap(), result: Ok(pages_reply(&home, &first, &second)) });
    settle(&mut rt);

    press(&mut rt, Key::Down);
    assert_eq!(rt.state.drawer.selected, row_at(&rt, "Second walk"));
    press(&mut rt, Key::Enter);
    settle(&mut rt);

    // Drawer closed, first post was saved on disk before switching, second post is open.
    assert!(!rt.state.drawer.open);
    assert!(std::fs::read_to_string(&first).unwrap().contains("Unsaved line."), "unsaved edit written before switch");
    assert_eq!(rt.state.path, second);
    assert_eq!(rt.state.title, "Second walk");
    assert_eq!(text_of(&rt, "title").as_deref(), Some("Second walk"));
    assert_eq!(rt.state.version, 1);
    assert_eq!(rt.state.edit.text, "Second body.\n");
    assert_eq!(rubric_app::state::full_text(&rt.state), "---\ntitle: Second walk\ndate: 2025-11-04\n---\n\nSecond body.\n");
    assert!(editor_focused(&rt));

    // Sent didClose for first, then didOpen and rubric/cursor for second.
    let msgs: Vec<Value> = std::iter::from_fn(|| sent.try_recv().ok()).collect();
    let close_i = msgs.iter().position(|m| m["method"] == "textDocument/didClose" && m["params"]["textDocument"]["uri"] == rubric_app::state::file_uri(&first))
        .expect("didClose for first post");
    let open_i = msgs.iter().position(|m| m["method"] == "textDocument/didOpen" && m["params"]["textDocument"]["uri"] == rubric_app::state::file_uri(&second) && m["params"]["textDocument"]["version"] == 1)
        .expect("didOpen for second post");
    let cursor_i = msgs.iter().position(|m| m["method"] == "rubric/cursor" && m["params"]["uri"] == rubric_app::state::file_uri(&second))
        .expect("rubric/cursor for second post");
    assert!(close_i < open_i && open_i < cursor_i, "order: close={close_i} open={open_i} cursor={cursor_i}");

    // Undo does not bring back the first post's text.
    rt.update(|s, _| { s.edit.undo(); });
    assert_eq!(rt.state.edit.text, "Second body.\n");

    // Late answers for the first post change nothing.
    assert!(!rubric_app::state::incoming(&mut rt.state, Incoming::Response {
        id: stale_draft_id,
        result: Ok(json!({ "words": "a clock", "status": "ready", "name": "clock" })),
    }));
    assert!(!rubric_app::state::incoming(&mut rt.state, Incoming::Response {
        id: 999_999,
        result: Ok(json!({ "items": [{ "insertText": "::: quote" }] })),
    }));
    assert!(rt.state.panels.is_empty());
    assert!(rt.state.ghost.is_none());

    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn failed_save_or_unreadable_target_keeps_first_post_open() {
    let (mut rt, sent, dir, home, first, second) = site_runtime("blocked");

    // 1. First post cannot be written: remove its parent dir path (or point path to a missing dir).
    rt.update(|s, _| {
        s.path = dir.join("missing/first.md");
        s.uri = rubric_app::state::file_uri(&s.path);
        s.disk = None;
    });
    rt.ime(Ime::Commit("Unsaved!\n".into()));
    rt.frame(1.0 / 60.0);
    while sent.try_recv().is_ok() {}

    cmd_key(&mut rt, 'o', false);
    settle(&mut rt);
    let req = sent.try_recv().expect("rubric/pages");
    let first_uri = rt.state.uri.clone();
    tell(&mut rt, Incoming::Response {
        id: req["id"].as_i64().unwrap(),
        result: Ok(json!({
            "site": "Low Tide",
            "pages": [
                { "uri": rubric_app::state::file_uri(&home), "kind": "home", "title": "Low Tide", "draft": false },
                { "uri": first_uri, "kind": "post", "title": "First walk", "date": "2026-06-12", "draft": false },
                { "uri": rubric_app::state::file_uri(&second), "kind": "post", "title": "Second walk", "date": "2025-11-04", "draft": false }
            ]
        })),
    });
    settle(&mut rt);

    press(&mut rt, Key::Down);
    press(&mut rt, Key::Enter);
    settle(&mut rt);

    // Switch was refused: first post stays open with its unsaved text and failed-save status.
    assert_eq!(rt.state.path, dir.join("missing/first.md"));
    assert!(rt.state.edit.text.contains("Unsaved!"));
    assert!(rt.state.save_error.is_some());
    let msgs: Vec<Value> = std::iter::from_fn(|| sent.try_recv().ok()).collect();
    assert!(!msgs.iter().any(|m| m["method"] == "textDocument/didClose"), "no didClose on failed save");

    // 2. Clean first post, but second post is gone on disk: stays on first and shows Post not opened.
    rt.update(|s, _| {
        s.path = first.clone();
        s.uri = rubric_app::state::file_uri(&first);
        s.saved = s.edit.text.clone();
        s.save_error = None;
        s.disk = rubric_app::state::DiskStamp::of(&first);
    });
    std::fs::remove_file(&second).unwrap();
    cmd_key(&mut rt, 'o', false);
    settle(&mut rt);
    let req = sent.try_recv().expect("rubric/pages");
    tell(&mut rt, Incoming::Response { id: req["id"].as_i64().unwrap(), result: Ok(pages_reply(&home, &first, &second)) });
    settle(&mut rt);
    press(&mut rt, Key::Down);
    press(&mut rt, Key::Enter);
    settle(&mut rt);

    assert_eq!(rt.state.path, first, "first post stays open when target cannot be read");
    let said = rubric_app::draft::line(&rt.state).expect("status says Post not opened");
    assert_eq!(said.tone, rubric_app::draft::Tone::Warn);
    let msgs: Vec<Value> = std::iter::from_fn(|| sent.try_recv().ok()).collect();
    assert!(!msgs.iter().any(|m| m["method"] == "textDocument/didClose"), "no didClose on read error");

    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn in_page_only_view_the_page_gives_way_to_the_drawer_and_returns_on_close() {
    use rubric_app::page::PageCmd;
    let (mut rt, sent, dir, home, first, second) = site_runtime("page-only");
    // The site's first post is a draft: the page sits under the Draft strip throughout.

    cmd_key(&mut rt, '3', false);
    settle_slide(&mut rt);
    assert_eq!(rt.state.split, 0.0);
    let resting = rect_of(&rt, "page");
    assert_eq!(resting[0], rubric_app::DIVIDER);
    assert_eq!(page_size(&rt), (994, (660 - BAND) as u32));

    // Open drawer in page-only view: drawer sits in its final place [0..300] from Frame 0, while
    // page slides smoothly right over 140 ms at its larger width (994) and is sized ONCE to 700 at rest.
    rt.key(KeyEvent { key: Key::Command('o'), mods: Mods { cmd: true, ..Mods::default() } });
    rt.frame(1.0 / 60.0);
    let drawer_f0 = rt.presented("drawer").unwrap().0;
    assert_eq!(drawer_f0[0], 0.0, "drawer laid out at final x=0 from Frame 0");
    assert_eq!(drawer_f0[2], 300.0, "drawer laid out at final width 300 from Frame 0");
    let mid_x = rt.presented("page").unwrap().0[0];
    assert!(mid_x > 6.0 && mid_x < 300.0, "page slides over 140 ms (not one step), frame 1 x={mid_x}");
    assert_eq!(page_size(&rt).0, 994, "keeps larger width 994 during open slide");
    let (open_cmds, xs) = slide(&mut rt);
    assert!(xs.len() >= 4, "multi-frame 140 ms open slide: {xs:?}");
    assert_eq!(open_cmds, vec![PageCmd::Size { w: 700, h: (660 - BAND) as u32 }], "sized once at rest");

    let req = sent.try_recv().expect("rubric/pages");
    tell(&mut rt, Incoming::Response { id: req["id"].as_i64().unwrap(), result: Ok(pages_reply(&home, &first, &second)) });
    settle(&mut rt);

    let shifted = rect_of(&rt, "page");
    assert!((shifted[0] - 300.0).abs() < 0.5, "page left {} != 300", shifted[0]);
    assert_eq!(page_size(&rt), (700, (660 - BAND) as u32));

    // Esc closes drawer: page is sized ONCE to 994 at start, drawer stays underneath at [0..300]
    // while page slides smoothly back to x=6 over 140 ms with no size sent, then unmounts.
    rt.key(KeyEvent { key: Key::Escape, mods: Mods::default() });
    rt.frame(1.0 / 60.0);
    assert_eq!(page_size(&rt), (994, (660 - BAND) as u32), "grows once to 994 before sliding back");
    assert!(rt.presented("drawer").is_some(), "drawer stays underneath while page slides back over it");
    let close_x = rt.presented("page").unwrap().0[0];
    assert!(close_x < 300.0 && close_x > 6.0, "page slides back over 140 ms, frame 1 x={close_x}");
    let (close_cmds, xs) = slide(&mut rt);
    assert!(xs.len() >= 4, "multi-frame 140 ms close slide: {xs:?}");
    assert!(close_cmds.is_empty(), "no size during the close slide: {close_cmds:?}");
    assert!(!rt.state.drawer.open);
    assert_eq!(rt.state.left_cover, 0.0);
    assert!(rt.presented("drawer").is_none(), "held drawer unmounted at rest");
    assert_eq!(rect_of(&rt, "page")[0], resting[0]);
    assert_eq!(page_size(&rt), (994, (660 - BAND) as u32));

    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_post_changed_on_disk_by_another_program_is_not_overwritten_and_reload_takes_its_text() {
    use rubric_app::state::{SaveState, save_state};
    let (mut rt, sent, dir, _home, first, _second) = site_runtime("disk-conflict");
    let external = "---\ntitle: Edited outside\ndate: 2026-06-12\n---\n\nWritten by another editor.\n";

    // Another program writes to the file on disk while the app has it open.
    std::fs::write(&first, external).unwrap();

    // User types in the app and waits past autosave's 1 s window: must NOT overwrite disk!
    rt.ime(Ime::Commit("Local edit.\n".into()));
    rt.frame(1.0 / 60.0);
    rt.frame(1.1);

    assert_eq!(std::fs::read_to_string(&first).unwrap(), external, "external edit is not overwritten");
    assert!(rt.state.disk_conflict);
    assert_eq!(save_state(&rt.state), SaveState::Failed);
    let said = rubric_app::draft::line(&rt.state).expect("status line shows conflict");
    assert_eq!(said.tone, rubric_app::draft::Tone::Warn);
    assert_eq!(said.actions.len(), 2);
    assert!(said.actions.iter().all(|(_, k)| k.is_none()), "neither action has a key");
    assert!(rt.find("status-action").is_some());
    assert!(rt.find("status-action-1").is_some());

    // Ctrl+S also refuses to overwrite.
    cmd_key(&mut rt, 's', false);
    rt.frame(1.0 / 60.0);
    assert_eq!(std::fs::read_to_string(&first).unwrap(), external);
    assert!(rt.state.disk_conflict);

    // Clicking Reload replaces the writing with the file's text, clears the conflict, and notifies server.
    while sent.try_recv().is_ok() {}
    let (ax, ay) = rt.find("status-action").unwrap();
    rt.pointer_down(ax, ay);
    rt.pointer_up(ax, ay);
    rt.frame(1.0 / 60.0);

    assert!(!rt.state.disk_conflict);
    assert_eq!(save_state(&rt.state), SaveState::Saved);
    assert_eq!(rubric_app::state::full_text(&rt.state), external);
    assert_eq!(rt.state.edit.text, "Written by another editor.\n");
    assert_eq!(rt.state.title, "Edited outside");
    let msgs: Vec<Value> = std::iter::from_fn(|| sent.try_recv().ok()).collect();
    assert!(msgs.iter().any(|m| m["method"] == "textDocument/didChange" && m["params"]["contentChanges"][0]["text"] == external));

    // Rewriting the exact same contents on disk (new mtime/inode, identical text) does NOT trigger
    // a false conflict when the user edits and saves.
    let same_via_tmp = dir.join("pages/posts/.first.tmp");
    std::fs::write(&same_via_tmp, external).unwrap();
    std::fs::rename(&same_via_tmp, &first).unwrap();
    rt.ime(Ime::Commit("More.\n".into()));
    rt.frame(1.0 / 60.0);
    rt.frame(1.1);
    assert!(!rt.state.disk_conflict, "unchanged disk content must not trigger conflict");
    assert_eq!(save_state(&rt.state), SaveState::Saved);
    assert!(std::fs::read_to_string(&first).unwrap().contains("\n\nMore.\nWritten by another editor.\n"));

    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn clean_post_takes_disk_changes_on_focus_drawer_and_switch_keeping_caret_line() {
    use rubric_app::state::{SaveState, save_state};
    let (mut rt, sent, dir, home, first, second) = site_runtime("clean-reload");
    let initial = "---\ntitle: First walk\n---\n\nLine four.\nLine five.\nLine six.\n";
    std::fs::write(&first, initial).unwrap();
    rt.update(|s, _| {
        rubric_app::state::open_document(s, first.clone(), initial.into());
        // Put caret on body line 1 ("Line five."), column 4.
        let pos = rubric_app::position::byte_at(&s.edit.text, 1, 4);
        s.edit.set_caret(pos);
        s.last_range = s.edit.range();
    });
    rt.frame(1.0 / 60.0);
    while sent.try_recv().is_ok() {}

    // 1. Focus loss + gain when nothing changed on disk: with no focused input (Rune hides and
    // restores a focused input's caret on window focus changes), unchanged focus skips view rebuild.
    rt.update(|s, _| s.edit.focused = false);
    rt.frame(1.0 / 60.0);
    let commits_before = rt.stats.commits;
    rt.window_focus(false);
    rt.frame(1.0 / 60.0);
    rt.window_focus(true);
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.stats.commits, commits_before, "unchanged focus gain skips view rebuild via live_only");
    assert_eq!(rubric_app::state::full_text(&rt.state), initial);
    assert!(rubric_app::draft::line(&rt.state).is_none());
    rt.update(|s, _| s.edit.focused = true);
    rt.frame(1.0 / 60.0);

    // 2. External change while clean + window regains focus: takes disk text silently, keeps body caret line 1.
    let v2 = "---\ntitle: Updated outside\n---\n\nAlpha.\nBeta gamma.\nDelta.\n";
    std::fs::write(&first, v2).unwrap();
    rt.window_focus(false);
    rt.frame(1.0 / 60.0);
    rt.window_focus(true);
    rt.frame(1.0 / 60.0);
    assert_eq!(rubric_app::state::full_text(&rt.state), v2);
    assert_eq!(std::fs::read_to_string(&first).unwrap(), v2);
    assert_eq!(save_state(&rt.state), SaveState::Saved);
    assert!(!rt.state.disk_conflict);
    assert!(rubric_app::draft::line(&rt.state).is_none(), "no status message on clean reload");
    assert_eq!(rubric_app::position::line_char(&rt.state.edit.text, rt.state.edit.focus).0, 1, "caret stays on body line 1");
    let msgs: Vec<Value> = std::iter::from_fn(|| sent.try_recv().ok()).collect();
    assert!(msgs.iter().any(|m| m["method"] == "textDocument/didChange" && m["params"]["contentChanges"][0]["text"] == v2));

    // 3. External change shrinks file to fewer lines + drawer opens: silently takes text, clamps caret to last line.
    let v3 = "Short one.\nShort two.";
    std::fs::write(&first, v3).unwrap();
    cmd_key(&mut rt, 'o', false);
    settle(&mut rt);
    assert_eq!(rubric_app::state::full_text(&rt.state), v3);
    assert_eq!(std::fs::read_to_string(&first).unwrap(), v3);
    assert!(rubric_app::draft::line(&rt.state).is_none());
    assert_eq!(rubric_app::position::line_char(&rt.state.edit.text, rt.state.edit.focus).0, 1, "caret clamps to last line");
    let req = sent.try_recv().expect("didChange before rubric/pages");
    let pages_req = if req["method"] == "rubric/pages" {
        req
    } else {
        std::iter::from_fn(|| sent.try_recv().ok()).find(|m| m["method"] == "rubric/pages").expect("rubric/pages")
    };
    tell(&mut rt, Incoming::Response { id: pages_req["id"].as_i64().unwrap(), result: Ok(pages_reply(&home, &first, &second)) });
    settle(&mut rt);

    // 4. External change while clean + switching to an unreadable post: checks before switch and keeps updated disk text.
    let v4 = "Before switch.\nSecond line.\n";
    std::fs::write(&first, v4).unwrap();
    std::fs::remove_file(&second).unwrap();
    press(&mut rt, Key::Down);
    press(&mut rt, Key::Enter);
    settle(&mut rt);
    assert_eq!(rt.state.path, first);
    assert_eq!(rubric_app::state::full_text(&rt.state), v4);
    assert_eq!(std::fs::read_to_string(&first).unwrap(), v4);

    // 5. Restore second post, external change while clean, switch succeeds without overwriting first.
    let second_body = "---\ntitle: Second walk\n---\n\nSecond body.\n";
    std::fs::write(&second, second_body).unwrap();
    let v5 = "Final external.\n";
    std::fs::write(&first, v5).unwrap();
    rt.update(|s, tx| {
        assert!(rubric_app::state::switch_document(s, second.clone(), tx));
    });
    assert_eq!(std::fs::read_to_string(&first).unwrap(), v5, "external edit preserved on clean switch");
    assert_eq!(rt.state.path, second);
    assert_eq!(rubric_app::state::full_text(&rt.state), second_body);

    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn conflict_blocks_switching_and_overwrite_clears_conflict_and_saves_at_once() {
    use rubric_app::state::{SaveState, save_state};
    let (mut rt, sent, dir, home, first, second) = site_runtime("conflict-overwrite");
    let external = "---\ntitle: Disk version\n---\n\nWritten elsewhere.\n";

    // Make unsaved writing in the app, and change the file on disk.
    rt.ime(Ime::Commit("App version.\n".into()));
    rt.frame(1.0 / 60.0);
    let app_text = rubric_app::state::full_text(&rt.state);
    std::fs::write(&first, external).unwrap();

    // Window regains focus: flags conflict without dropping app text or overwriting disk.
    rt.window_focus(false);
    rt.frame(1.0 / 60.0);
    rt.window_focus(true);
    rt.frame(1.0 / 60.0);
    assert!(rt.state.disk_conflict);
    assert_eq!(save_state(&rt.state), SaveState::Failed);
    assert_eq!(rubric_app::state::full_text(&rt.state), app_text);
    assert_eq!(std::fs::read_to_string(&first).unwrap(), external);

    // Switching posts stays refused while conflict is active.
    while sent.try_recv().is_ok() {}
    cmd_key(&mut rt, 'o', false);
    settle(&mut rt);
    let req = sent.try_recv().expect("rubric/pages");
    tell(&mut rt, Incoming::Response { id: req["id"].as_i64().unwrap(), result: Ok(pages_reply(&home, &first, &second)) });
    settle(&mut rt);
    press(&mut rt, Key::Down);
    press(&mut rt, Key::Enter);
    settle(&mut rt);

    assert_eq!(rt.state.path, first, "switch refused during conflict");
    assert!(rt.state.disk_conflict);
    assert_eq!(rubric_app::state::full_text(&rt.state), app_text);
    assert_eq!(std::fs::read_to_string(&first).unwrap(), external);
    let msgs: Vec<Value> = std::iter::from_fn(|| sent.try_recv().ok()).collect();
    assert!(!msgs.iter().any(|m| m["method"] == "textDocument/didClose"), "no didClose while conflicted");

    // Clicking Overwrite (second action) clears conflict and writes the app's text over the file at once.
    let (ox, oy) = rt.find("status-action-1").expect("Overwrite action");
    rt.pointer_down(ox, oy);
    rt.pointer_up(ox, oy);
    rt.frame(1.0 / 60.0);

    assert!(!rt.state.disk_conflict);
    assert_eq!(save_state(&rt.state), SaveState::Saved);
    assert_eq!(rubric_app::state::full_text(&rt.state), app_text);
    assert_eq!(std::fs::read_to_string(&first).unwrap(), app_text);

    // Switching posts now succeeds.
    rt.update(|s, tx| {
        assert!(rubric_app::state::switch_document(s, second.clone(), tx));
    });
    assert_eq!(rt.state.path, second);

    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn closing_with_a_conflict_rescues_writing_outside_pages_without_overwriting_disk() {
    // Case 1: conflict already flagged before closing, inside a site with rubric.md.
    let (mut rt, _sent, dir, _home, first, _second) = site_runtime("close-conflict");
    let external = "---\ntitle: External\n---\n\nFrom another program.\n";
    rt.ime(Ime::Commit("Unsaved in app.\n".into()));
    rt.frame(1.0 / 60.0);
    let app_text = rubric_app::state::full_text(&rt.state);
    std::fs::write(&first, external).unwrap();
    rt.frame(1.1);
    assert!(rt.state.disk_conflict);
    assert_eq!(std::fs::read_to_string(&first).unwrap(), external);

    rubric_app::state::shut(&mut rt.state);

    let pages_dir = dir.join("pages");
    let unsaved = rubric_app::state::unsaved_path(&first);
    assert_eq!(unsaved, dir.join(".rubric/unsaved/posts/first.md"));
    assert!(!unsaved.starts_with(&pages_dir), "rescue file must never be inside pages/");
    assert_eq!(std::fs::read_to_string(&first).unwrap(), external, "original post untouched on close");
    assert_eq!(std::fs::read_to_string(&unsaved).unwrap(), app_text, "unsaved writing kept in .rubric/unsaved/");
    let post_files: Vec<_> = std::fs::read_dir(dir.join("pages/posts")).unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert!(!post_files.iter().any(|n| n.contains("unsaved")), "no rescue file in pages/posts/: {post_files:?}");
    std::fs::remove_dir_all(&dir).unwrap();

    // Case 2: conflict not yet detected before immediate close (within 1 s autosave window).
    let (mut rt2, _sent2, dir2, _home2, first2, _second2) = site_runtime("close-conflict-immediate");
    rt2.ime(Ime::Commit("Immediate close.\n".into()));
    rt2.frame(1.0 / 60.0);
    let app_text2 = rubric_app::state::full_text(&rt2.state);
    std::fs::write(&first2, external).unwrap();
    assert!(!rt2.state.disk_conflict);

    rubric_app::state::shut(&mut rt2.state);

    let unsaved2 = rubric_app::state::unsaved_path(&first2);
    assert_eq!(unsaved2, dir2.join(".rubric/unsaved/posts/first.md"));
    assert!(!unsaved2.starts_with(dir2.join("pages")));
    assert_eq!(std::fs::read_to_string(&first2).unwrap(), external, "original post untouched on immediate close");
    assert_eq!(std::fs::read_to_string(&unsaved2).unwrap(), app_text2, "unsaved writing kept on immediate close");
    std::fs::remove_dir_all(&dir2).unwrap();

    // Case 3: no site root (no rubric.md) falls back to system temp dir, never inside pages/.
    let (mut rt3, _sent3, dir3, _home3, _first3, _second3) = site_runtime("close-conflict-no-site");
    std::fs::remove_file(dir3.join("rubric.md")).unwrap();
    let orphan = dir3.join(format!("pages/posts/orphan-{}.md", std::process::id()));
    std::fs::write(&orphan, external).unwrap();
    rt3.update(|s, _| {
        rubric_app::state::open_document(s, orphan.clone(), external.into());
    });
    rt3.ime(Ime::Commit("Orphan unsaved.\n".into()));
    rt3.frame(1.0 / 60.0);
    let app_text3 = rubric_app::state::full_text(&rt3.state);
    let external_orphan = "---\ntitle: External orphan\n---\n\nChanged outside.\n";
    std::fs::write(&orphan, external_orphan).unwrap();

    rubric_app::state::shut(&mut rt3.state);

    let unsaved3 = rubric_app::state::unsaved_path(&orphan);
    assert!(unsaved3.starts_with(std::env::temp_dir()), "falls back to temp dir: {}", unsaved3.display());
    assert!(!unsaved3.starts_with(dir3.join("pages")), "fallback must never be inside pages/");
    assert_eq!(std::fs::read_to_string(&orphan).unwrap(), external_orphan);
    assert_eq!(std::fs::read_to_string(&unsaved3).unwrap(), app_text3);
    let _ = std::fs::remove_file(&unsaved3);
    std::fs::remove_dir_all(&dir3).unwrap();

    // Case 4: closing with no conflict writes the post and creates no rescue file.
    let (mut rt4, _sent4, dir4, _home4, first4, _second4) = site_runtime("close-no-conflict");
    rt4.ime(Ime::Commit("Normal edit.\n".into()));
    rt4.frame(1.0 / 60.0);
    let app_text4 = rubric_app::state::full_text(&rt4.state);
    rubric_app::state::shut(&mut rt4.state);
    assert_eq!(std::fs::read_to_string(&first4).unwrap(), app_text4);
    assert!(!rubric_app::state::unsaved_path(&first4).exists(), "no rescue file without conflict");
    std::fs::remove_dir_all(&dir4).unwrap();
}

// ---------------------------------------------------------------------------
// Shell, part 2 — Sitting 4: a post's details
// ---------------------------------------------------------------------------

fn title_focused(rt: &Runtime<State>) -> bool {
    rt.elements().into_iter().any(|e| e.key.as_deref() == Some("post-title") && e.focused)
}

#[test]
fn a_pick_on_the_bodys_third_line_asks_the_server_with_the_front_matter_shift_and_accepts_on_that_body_line() {
    // 6 lines of front matter + blank line = line offset 7 (lines 0..=6).
    let file = "---\ntitle: \"Coast walk\"\ndate: 2026-06-12\ndraft: true\ntags: [coast]\n---\n\nLine zero.\nLine one.\n::: a quote\n:::\n";
    let mut rt = runtime(file, 0);
    assert_eq!(rubric_app::state::line_shift(&rt.state), 7);
    assert_eq!(rt.state.edit.text, "Line zero.\nLine one.\n::: a quote\n:::\n");

    let (client, sent) = rubric_app::lsp::Client::recording();
    rubric_app::state::connected(&mut rt.state, client);
    let open = sent.try_recv().unwrap();
    assert_eq!(open["method"], "textDocument/didOpen");
    assert_eq!(open["params"]["textDocument"]["text"], file);
    let cur0 = sent.try_recv().unwrap();
    assert_eq!(cur0["method"], "rubric/cursor");
    assert_eq!(cur0["params"]["line"], 7, "body line 0 sent as file line 7");

    // Put caret at the end of body line 2 (`::: a quote`, the body's third line).
    let end = rubric_app::position::line_range(&rt.state.edit.text, 2).end;
    rt.update(|s, _| {
        s.edit.set_caret(end);
        rubric_app::state::moved(s);
    });
    let msgs: Vec<Value> = std::iter::from_fn(|| sent.try_recv().ok()).collect();
    let cur = msgs.iter().find(|m| m["method"] == "rubric/cursor").expect("cursor");
    assert_eq!(cur["params"]["line"], 9, "body line 2 -> file line 9");
    let ic = msgs.iter().find(|m| m["method"] == "textDocument/inlineCompletion").expect("inlineCompletion");
    assert_eq!(ic["params"]["position"]["line"], 9, "pick asked at body line 2 + 7 = 9");
    let id = ic["id"].as_i64().unwrap();

    // Server responds in whole-file lines (line 9).
    let result = json!([{
        "insertText": " → quote",
        "range": { "start": { "line": 9, "character": 11 }, "end": { "line": 9, "character": 11 } },
        "command": { "title": "Pin", "command": "rubric.pin", "arguments": [{ "line": 9, "text": "::: quote" }] }
    }]);
    rubric_app::state::incoming(&mut rt.state, rubric_app::lsp::Incoming::Response { id, result: Ok(result) });
    rt.frame(1.0 / 60.0);
    assert!(rt.find("ghost").is_some(), "ghost drawn on body line 2");

    press(&mut rt, Key::Tab);
    assert_eq!(rt.state.edit.text, "Line zero.\nLine one.\n::: quote\n:::\n");
    assert!(rubric_app::state::full_text(&rt.state).starts_with("---\ntitle: \"Coast walk\"\n"));
}

#[test]
fn diagnostics_shift_to_body_lines_and_front_matter_diagnostics_are_dropped() {
    let file = "---\ntitle: \"Coast walk\"\ndate: 2026-06-12\n---\n\nFirst line.\n::: new: a brass bell\n:::\n";
    let mut rt = runtime(file, 0);
    let shift = rubric_app::state::line_shift(&rt.state);
    assert_eq!(shift, 5);
    let uri = rt.state.uri.clone();
    rubric_app::state::incoming(&mut rt.state, rubric_app::lsp::Incoming::Notification {
        method: "textDocument/publishDiagnostics".into(),
        params: json!({
            "uri": uri,
            "diagnostics": [
                { "source": "rubric", "code": "new-part", "range": { "start": { "line": 2, "character": 0 }, "end": { "line": 2, "character": 10 } }, "message": "fm", "data": {} },
                { "source": "rubric", "code": "draft-ready", "range": { "start": { "line": 6, "character": 0 }, "end": { "line": 6, "character": 20 } }, "message": "ok", "data": { "name": "brass-bell" } }
            ]
        }),
    });
    assert_eq!(rt.state.drafts.len(), 1, "front-matter diagnostic dropped");
    assert_eq!(rt.state.drafts[0].0, 1, "file line 6 -> body line 1");
    assert!(matches!(rt.state.drafts[0].1, rubric_app::draft::Status::Ready { ref name, .. } if name == "brass-bell"));
}

#[test]
fn typing_in_title_rewrites_only_title_line_and_caret_trades_between_title_and_writing() {
    let dir = std::env::temp_dir().join(format!("rubric-app-s4-title-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("walk.md");
    let raw = "---\n# keep this comment\ntitle: Old title\ndate: 2026-06-12\nhide: [comments]\n---\n\nBody text.\n";
    std::fs::write(&path, raw).unwrap();

    let mut s = State::open(path.clone(), raw.into());
    s.width = 1000.0;
    s.height = 700.0;
    let (client, sent) = rubric_app::lsp::Client::recording();
    rubric_app::state::connected(&mut s, client);
    let mut rt = Runtime::with_text(s, rubric_app::view, (1000.0, 700.0), Env::new(false, 1.0), rubric_app::fonts::text_system());
    rt.on_key = Some(rubric_app::editor::window_key);
    rt.frame(0.0);
    while sent.try_recv().is_ok() {}

    assert!(editor_focused(&rt));
    assert_eq!(rt.state.edit.range(), (0, 0));

    // Up at start of writing moves focus to end of title.
    press(&mut rt, Key::Up);
    assert!(title_focused(&rt), "Up at writing start focuses title");
    assert_eq!(rt.state.title_edit.range(), ("Old title".len(), "Old title".len()));

    // Typing in title updates top row, sends full file, leaves comment & unmanaged keys intact.
    rt.ime(Ime::Commit(" updated".into()));
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.title, "Old title updated");
    assert_eq!(text_of(&rt, "title").as_deref(), Some("Old title updated"));
    let expected = "---\n# keep this comment\ntitle: Old title updated\ndate: 2026-06-12\nhide: [comments]\n---\n\nBody text.\n";
    assert_eq!(rubric_app::state::full_text(&rt.state), expected);
    let change = std::iter::from_fn(|| sent.try_recv().ok()).find(|m| m["method"] == "textDocument/didChange").expect("didChange");
    assert_eq!(change["params"]["contentChanges"][0]["text"], expected);

    // Save writes the exact front matter + body.
    cmd_key(&mut rt, 's', false);
    rt.frame(1.0 / 60.0);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), expected);

    // Return in title moves caret to start of writing and never inserts a newline.
    press(&mut rt, Key::Enter);
    assert!(editor_focused(&rt), "Return in title focuses writing");
    assert_eq!(rt.state.edit.range(), (0, 0));
    assert!(!rt.state.title_edit.text.contains('\n'));

    // Backspace at writing start moves caret back to title end.
    press(&mut rt, Key::Backspace);
    assert!(title_focused(&rt), "Backspace at writing start focuses title");
    assert_eq!(rt.state.title_edit.range(), ("Old title updated".len(), "Old title updated".len()));

    // Down at title end goes to writing start.
    press(&mut rt, Key::Down);
    assert!(editor_focused(&rt), "Down at title end focuses writing");
    assert_eq!(rt.state.edit.range(), (0, 0));

    // Undo in writing never crosses into front matter.
    rt.ime(Ime::Commit("X".into()));
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.edit.text, "XBody text.\n");
    cmd_key(&mut rt, 'z', false);
    rt.frame(1.0 / 60.0);
    cmd_key(&mut rt, 'z', false);
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.edit.text, "Body text.\n");
    assert_eq!(rt.state.title, "Old title updated", "undo in writing never touches title");

    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn post_panel_toggles_draft_keeps_unreadable_date_updates_tags_and_esc_returns_keys() {
    let raw = "---\ntitle: Three days\ndate: 2026-06-12\ntags: [coast]\n---\n\nThe path.\n";
    let mut rt = runtime(raw, 0);
    let (client, sent) = rubric_app::lsp::Client::recording();
    rubric_app::state::connected(&mut rt.state, client);
    rt.frame(1.0 / 60.0);
    while sent.try_recv().is_ok() {}

    // Open Post panel with Ctrl+Shift+I.
    cmd_key(&mut rt, 'i', true);
    rt.frame(1.0 / 60.0);
    assert!(rubric_app::post::open(&rt.state));
    assert!(rt.find("panel-0").is_some());

    // Move Down from Title -> Date -> Draft, toggle Draft ON (adds `draft: true`).
    press(&mut rt, Key::Down); // Date
    press(&mut rt, Key::Down); // Draft
    press(&mut rt, Key::Enter);
    assert!(rubric_app::state::full_text(&rt.state).contains("\ndraft: true\n---"), "draft line added");
    assert!(rubric_app::post::quiet_text(&rt.state).unwrap().contains("Draft"));

    // Toggle Draft OFF (removes `draft:` line completely).
    press(&mut rt, Key::Enter);
    assert!(!rubric_app::state::full_text(&rt.state).contains("draft:"), "draft line removed");
    assert!(!rubric_app::post::quiet_text(&rt.state).unwrap().contains("Draft"));

    // Move Up to Date, type an unreadable date: the front matter keeps its date, the field the text.
    press(&mut rt, Key::Up); // Date
    press(&mut rt, Key::Enter); // activate Date field
    assert!(field_focused(&rt));
    cmd_key(&mut rt, 'a', false);
    rt.frame(1.0 / 60.0);
    let before = rubric_app::state::full_text(&rt.state);
    rt.ime(Ime::Commit("early summer".into()));
    rt.frame(1.0 / 60.0);
    assert_eq!(rubric_app::state::full_text(&rt.state), before, "nothing written a keystroke at a time");
    press(&mut rt, Key::Enter);
    assert_eq!(rubric_app::state::full_text(&rt.state), before, "an unreadable date is not written");
    assert_eq!(rt.state.field.text, "early summer", "the field keeps the text");
    assert!(rubric_app::post::date_unread(&rt.state, &rt.state.field.text));

    // A readable date is written on leaving the field, not before.
    press(&mut rt, Key::Enter); // the field takes the keys again
    assert!(field_focused(&rt));
    cmd_key(&mut rt, 'a', false);
    rt.frame(1.0 / 60.0);
    rt.ime(Ime::Commit("July 4, 2026".into()));
    rt.frame(1.0 / 60.0);
    assert!(rubric_app::state::full_text(&rt.state).contains("date: 2026-06-12\n"));

    // Move Down twice to Tags, replace with comma-separated tags.
    press(&mut rt, Key::Down); // Draft
    assert!(rubric_app::state::full_text(&rt.state).contains("date: 2026-07-04\n"), "read on leaving: {}", rubric_app::state::full_text(&rt.state));
    press(&mut rt, Key::Down); // Tags
    press(&mut rt, Key::Enter);
    cmd_key(&mut rt, 'a', false);
    rt.frame(1.0 / 60.0);
    rt.ime(Ime::Commit("coast, walking".into()));
    rt.frame(1.0 / 60.0);
    press(&mut rt, Key::Enter);
    assert!(rubric_app::state::full_text(&rt.state).contains("tags: [coast, walking]\n"));

    // Esc closes Post panel and returns keys to the writing.
    press(&mut rt, Key::Escape);
    assert!(!rubric_app::post::open(&rt.state));
    assert!(editor_focused(&rt));
    rt.ime(Ime::Commit("A".into()));
    rt.frame(1.0 / 60.0);
    assert!(rt.state.edit.text.starts_with("AThe path."));
}

#[test]
fn unreadable_front_matter_opens_in_writing_with_no_title_field_or_quiet_line() {
    for raw in [
        "---\ntitle: Unclosed\nBody line.\n",
        "---\ntitle: Walk\ntags:\n  - coast\n  - walking\n---\n\nBody line.\n",
        "---\ntitle: Walk\ndraft: maybe\n---\n\nBody line.\n",
    ] {
        let mut rt = runtime(raw, 0);
        assert!(!rt.state.post.is_managed());
        assert_eq!(rt.state.edit.text, raw);
        assert!(rt.find("post-title").is_none(), "no title field for raw post");
        assert!(rt.find("post-quiet").is_none(), "no quiet line for raw post");
        // Ctrl+Shift+I does nothing on a Raw post.
        cmd_key(&mut rt, 'i', true);
        rt.frame(1.0 / 60.0);
        assert!(rt.state.panels.is_empty());
    }
}

#[test]
fn a_post_with_no_front_matter_opens_empty_title_and_creates_front_matter_on_first_detail_edit() {
    let mut rt = runtime("First paragraph.\n", 0);
    assert!(rt.state.post.is_managed());
    assert!(rt.find("post-title").is_some());
    assert!(rt.find("post-quiet").is_some());
    assert_eq!(rt.state.title, "Untitled");
    assert_eq!(rubric_app::state::full_text(&rt.state), "First paragraph.\n");

    press(&mut rt, Key::Up);
    assert!(title_focused(&rt));
    rt.ime(Ime::Commit("Fresh post".into()));
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.title, "Fresh post");
    assert_eq!(rubric_app::state::full_text(&rt.state), "---\ntitle: Fresh post\n---\n\nFirst paragraph.\n");
}

// ---------------------------------------------------------------------------
// Shell, part 2 — Sitting 5: making and changing posts
// ---------------------------------------------------------------------------

/// The drawer open on `site_runtime`'s site with its pages listed.
fn drawer_with_rows(name: &str) -> (Runtime<State>, std::sync::mpsc::Receiver<Value>, PathBuf) {
    let (mut rt, sent, dir, home, first, second) = site_runtime(name);
    cmd_key(&mut rt, 'o', false);
    settle(&mut rt);
    let req = sent.try_recv().expect("rubric/pages");
    tell(&mut rt, Incoming::Response { id: req["id"].as_i64().unwrap(), result: Ok(pages_reply(&home, &first, &second)) });
    settle(&mut rt);
    while sent.try_recv().is_ok() {}
    (rt, sent, dir)
}

fn settings_opened(rt: &mut Runtime<State>) -> std::rc::Rc<std::cell::Cell<u32>> {
    let opened = std::rc::Rc::new(std::cell::Cell::new(0));
    let o = opened.clone();
    rt.update(move |s, _| s.on_open_settings = Some(Box::new(move |_| o.set(o.get() + 1))));
    opened
}

#[test]
fn the_plus_beside_posts_makes_a_new_post() {
    let (mut rt, _sent, dir) = drawer_with_rows("s10-plus");
    press_named(&mut rt, "New post");
    let made = dir.join("pages/posts/untitled.md");
    assert_eq!(rt.state.path, made);
    assert!(made.is_file());
    assert!(!rt.state.drawer.open);
    assert!(title_focused(&rt));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_gears_open_settings_from_the_drawer_and_the_toolbar() {
    let (mut rt, _sent, dir) = drawer_with_rows("s10-gear");
    let opened = settings_opened(&mut rt);
    // The drawer's foot holds the site's theme at the left and the gear at the right.
    let foot = rect_of(&rt, "drawer-foot");
    let theme = rect_of(&rt, "drawer-theme");
    let gear = rect_of(&rt, "drawer-gear");
    assert!(theme[0] + theme[2] <= gear[0], "the palette sits left of the gear");
    let (gx, gy) = named_in(&rt, "Settings", foot).unwrap();
    rt.pointer_move(gx, gy);
    rt.frame(1.0 / 60.0);
    rt.pointer_down(gx, gy);
    rt.pointer_up(gx, gy);
    rt.frame(1.0 / 60.0);
    assert_eq!(opened.get(), 1, "the drawer's gear opens Settings");
    if cfg!(target_os = "linux") {
        cmd_key(&mut rt, 'o', false);
        settle(&mut rt);
        assert!(!rt.state.drawer.open);
        // Settings closed (with its Esc): while open, a press here only closes it.
        rt.update(|s, _| rubric_app::state::close_settings(s));
        press_named(&mut rt, "Settings");
        assert_eq!(opened.get(), 2, "the toolbar's gear opens Settings");
        let gear = rect_of(&rt, "toolbar-settings");
        let close = rect_of(&rt, "toolbar-close");
        assert!(gear[0] + gear[2] <= close[0], "the gear sits left of close");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn up_from_the_first_row_reaches_the_sites_name_and_tab_reaches_the_gear() {
    let (mut rt, _sent, dir) = drawer_with_rows("s10-keys");
    let opened = settings_opened(&mut rt);
    // Up from the open post walks the rows to the first, then reaches the site's name.
    for _ in 0..rt.state.drawer.selected {
        press(&mut rt, Key::Up);
    }
    assert_eq!(rt.state.drawer.selected, 0);
    press(&mut rt, Key::Up);
    assert_eq!(rt.state.drawer.at, rubric_app::drawer::At::Header);
    press(&mut rt, Key::Down);
    assert_eq!((rt.state.drawer.at, rt.state.drawer.selected), (rubric_app::drawer::At::Row, 0));
    press(&mut rt, Key::Up);
    press(&mut rt, Key::Enter);
    settle(&mut rt);
    assert!(rt.state.site_settings.open, "Return on the name opens Site settings");
    rt.update(|s, _| rubric_app::settings::close_site_settings(s));
    assert!(!rt.state.site_settings.open && rt.state.drawer.open);

    // Tab goes along the foot as drawn: Theme, Parts, then the gear, where Return opens
    // Settings; Tab again goes back to the rows.
    press(&mut rt, Key::Tab);
    assert_eq!(rt.state.drawer.at, rubric_app::drawer::At::Palette);
    press(&mut rt, Key::Tab);
    assert_eq!(rt.state.drawer.at, rubric_app::drawer::At::Parts);
    press(&mut rt, Key::Tab);
    assert_eq!(rt.state.drawer.at, rubric_app::drawer::At::Gear);
    press(&mut rt, Key::Enter);
    assert_eq!(opened.get(), 1);
    press(&mut rt, Key::Tab);
    assert_eq!(rt.state.drawer.at, rubric_app::drawer::At::Row);
    press(&mut rt, Key::Enter);
    assert!(!rt.state.drawer.open, "Return on a row opens it");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Rests the pointer on the control named `name` past the tip's delay and returns the tip's
/// text and box (x, y, w, h).
fn tip_of(rt: &mut Runtime<State>, name: &str, area: [f32; 4]) -> (String, [f32; 4]) {
    let (x, y) = named_in(rt, name, area).unwrap_or_else(|| panic!("{name} is drawn"));
    rt.pointer_move(x, y);
    for _ in 0..40 {
        rt.frame(1.0 / 60.0);
    }
    let tip = shown_tip(rt).unwrap_or_else(|| panic!("{name} has a tip"));
    rt.pointer_move(1.0, rt.state.height - 2.0);
    for _ in 0..20 {
        rt.frame(1.0 / 60.0);
    }
    tip
}

fn overlaps(a: [f32; 4], b: [f32; 4]) -> bool {
    a[0] < b[0] + b[2] && b[0] < a[0] + a[2] && a[1] < b[1] + b[3] && b[1] < a[1] + a[3]
}

#[test]
fn the_drawers_tips_are_their_names_and_stay_off_the_page_in_page_only_view() {
    use rubric_app::toolbar::{Shortcut, chord};
    let (mut rt, _sent, dir) = drawer_with_rows("s10-tips");
    cmd_key(&mut rt, 'o', false);
    settle(&mut rt);
    cmd_key(&mut rt, '3', false);
    settle_slide(&mut rt);
    cmd_key(&mut rt, 'o', false);
    settle_slide(&mut rt);
    assert!(rt.state.drawer.open && rt.state.split == 0.0);
    let page = rect_of(&rt, "page");
    for (name, key) in [("Sites", Shortcut::Sites), ("New post", Shortcut::NewPost), ("Settings", Shortcut::Settings)] {
        let drawer = rect_of(&rt, "drawer");
        let (words, tip) = tip_of(&mut rt, name, drawer);
        assert!(!words.contains(&chord(key).label()), "{name}'s tip shows no key: {words:?}");
        assert!(!overlaps(tip, page), "{name}'s tip {tip:?} is clear of the page {page:?}");
        assert!(tip[0] + tip[2] <= rubric_app::drawer::WIDTH, "{name}'s tip stays in the drawer: {tip:?}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A tip shows after the pointer rests, and goes with a press, with the pointer leaving, and with
/// its control when that is no longer drawn.
#[test]
fn a_tip_goes_with_a_press_a_leave_and_its_control() {
    let (mut rt, _sent, dir) = drawer_with_rows("s11-tip-goes");
    settle_slide(&mut rt);
    assert!(rt.state.drawer.open);
    let (x, y) = named(&rt, "New post").expect("New post");
    let rest = |rt: &mut Runtime<State>| {
        rt.pointer_move(x, y);
        for _ in 0..40 {
            rt.frame(1.0 / 60.0);
        }
    };
    rt.pointer_move(x, y);
    rt.frame(1.0 / 60.0);
    assert!(shown_tip(&rt).is_none(), "not before the pointer rests");
    rest(&mut rt);
    assert_eq!(rt.state.tips.over.as_ref().map(|(at, _)| at.as_str()), Some("drawer-new-post"), "the + beside Posts");
    // Leaving.
    rt.pointer_move(rubric_app::drawer::WIDTH + 200.0, 300.0);
    rt.frame(1.0 / 60.0);
    assert!(shown_tip(&rt).is_none(), "leaving hides it");
    // A press elsewhere.
    rest(&mut rt);
    assert!(shown_tip(&rt).is_some());
    rt.pointer_down(rubric_app::drawer::WIDTH / 2.0, 300.0);
    rt.pointer_up(rubric_app::drawer::WIDTH / 2.0, 300.0);
    rt.frame(1.0 / 60.0);
    assert!(rt.state.tips.over.is_none(), "a press hides it");
    // Its control gone: the drawer closed by its key while the tip shows.
    if !rt.state.drawer.open {
        cmd_key(&mut rt, 'o', false);
        settle_slide(&mut rt);
    }
    rest(&mut rt);
    assert!(shown_tip(&rt).is_some());
    cmd_key(&mut rt, 'o', false);
    settle_slide(&mut rt);
    assert!(!rt.state.drawer.open);
    assert!(shown_tip(&rt).is_none(), "the tip went with its control: {:?}", rt.state.tips.over);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn ctrl_n_makes_new_post_opens_it_focuses_title_and_sends_did_open() {
    let (mut rt, sent, dir, _home, _first, _second) = site_runtime("s5-new-post");
    while sent.try_recv().is_ok() {}

    cmd_key(&mut rt, 'n', false);
    rt.frame(1.0 / 60.0);

    let expected_path = dir.join("pages/posts/untitled.md");
    assert_eq!(rt.state.path, expected_path);
    assert!(expected_path.is_file(), "untitled.md written on disk");
    let on_disk = std::fs::read_to_string(&expected_path).unwrap();
    assert!(on_disk.contains("title: \"\"\n"));
    assert!(on_disk.contains("draft: true\n"));
    assert_eq!(rt.state.title, "Untitled");
    assert!(title_focused(&rt), "caret starts in the title field");
    assert!(!rt.state.drawer.open);

    let msgs: Vec<Value> = std::iter::from_fn(|| sent.try_recv().ok()).collect();
    assert!(msgs.iter().any(|m| m["method"] == "textDocument/didClose"));
    let open = msgs.iter().find(|m| m["method"] == "textDocument/didOpen").expect("didOpen for new post");
    assert_eq!(open["params"]["textDocument"]["uri"], rubric_app::state::file_uri(&expected_path));
    assert!(msgs.iter().any(|m| m["method"] == "rubric/pages"), "asks rubric/pages after New post");

    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn leaving_titled_new_post_renames_once_and_second_leaving_does_not() {
    let (mut rt, sent, dir, home, first, _second) = site_runtime("s5-rename-on-leave");
    while sent.try_recv().is_ok() {}

    // Create new post and type a title.
    cmd_key(&mut rt, 'n', false);
    rt.frame(1.0 / 60.0);
    let untitled = dir.join("pages/posts/untitled.md");
    assert_eq!(rt.state.path, untitled);
    assert!(title_focused(&rt));
    rt.ime(Ime::Commit("Three days on the coast".into()));
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.title, "Three days on the coast");
    while sent.try_recv().is_ok() {}

    // Leaving by switching to `first` renames `untitled.md` -> `three-days-on-the-coast.md`.
    let first_clone = first.clone();
    rt.update(move |s, tx| {
        assert!(rubric_app::state::switch_document(s, first_clone, tx));
    });
    rt.frame(1.0 / 60.0);

    let renamed = dir.join("pages/posts/three-days-on-the-coast.md");
    assert!(!untitled.exists(), "untitled.md renamed away");
    assert!(renamed.is_file(), "renamed to title slug");
    let msgs: Vec<Value> = std::iter::from_fn(|| sent.try_recv().ok()).collect();
    let closed_old = msgs.iter().any(|m| {
        m["method"] == "textDocument/didClose"
            && m["params"]["textDocument"]["uri"] == rubric_app::state::file_uri(&untitled)
    });
    let opened_new = msgs.iter().any(|m| {
        m["method"] == "textDocument/didOpen"
            && m["params"]["textDocument"]["uri"] == rubric_app::state::file_uri(&renamed)
    });
    assert!(closed_old, "old untitled URI closed on server");
    assert!(opened_new, "renamed URI opened on server");

    // Re-open the renamed post, change its title, and leave a second time: file name must NOT change.
    let renamed_clone = renamed.clone();
    rt.update(move |s, tx| {
        assert!(rubric_app::state::switch_document(s, renamed_clone, tx));
    });
    rt.frame(1.0 / 60.0);
    press(&mut rt, Key::Up);
    assert!(title_focused(&rt));
    rt.ime(Ime::Commit(" updated".into()));
    rt.frame(1.0 / 60.0);

    let home_clone = home.clone();
    rt.update(move |s, tx| {
        assert!(rubric_app::state::switch_document(s, home_clone, tx));
    });
    rt.frame(1.0 / 60.0);
    assert!(renamed.is_file(), "second leave never renames again");
    assert!(!dir.join("pages/posts/three-days-on-the-coast-updated.md").exists());

    // Closing the window (`shut`) also renames an untitled draft with a title once.
    cmd_key(&mut rt, 'n', false);
    rt.frame(1.0 / 60.0);
    rt.ime(Ime::Commit("Evening tide".into()));
    rt.frame(1.0 / 60.0);
    rubric_app::state::shut(&mut rt.state);
    assert!(dir.join("pages/posts/evening-tide.md").is_file(), "shut renames titled untitled draft");
    assert!(!dir.join("pages/posts/untitled.md").exists());

    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn drawer_rename_changes_only_title_line_and_esc_cancels_cleanly() {
    let (mut rt, sent, dir, home, first, second) = site_runtime("s5-drawer-rename");
    let raw = "---\n# keep comment\ntitle: Second post\ndate: 2026-11-19\nhide: [comments]\n---\n\nSecond body.\n";
    std::fs::write(&second, raw).unwrap();

    // Open drawer and populate pages list.
    cmd_key(&mut rt, 'o', false);
    rt.frame(1.0 / 60.0);
    let pages_id = rt.state.pages_req.unwrap();
    let list = json!({
        "site": "Low Tide",
        "pages": [
            { "uri": rubric_app::state::file_uri(&home), "kind": "home", "title": "Low Tide", "draft": false },
            { "uri": rubric_app::state::file_uri(&first), "kind": "post", "title": "First post", "date": "2026-11-20", "draft": false },
            { "uri": rubric_app::state::file_uri(&second), "kind": "post", "title": "Second post", "date": "2026-11-19", "draft": false },
        ]
    });
    rubric_app::state::incoming(&mut rt.state, rubric_app::lsp::Incoming::Response { id: pages_id, result: Ok(list) });
    rt.frame(1.0 / 60.0);
    while sent.try_recv().is_ok() {}

    // Open post menu on `second`'s row, choose Rename, press Esc -> disk untouched.
    let at = row_at(&rt, "Second post");
    rt.update(move |s, tx| rubric_app::drawer::open_post_menu(s, at, tx));
    rt.frame(1.0 / 60.0);
    assert!(rubric_app::drawer::menu_open(&rt.state));
    press(&mut rt, Key::Enter); // Rename is first row
    assert!(rt.state.drawer.renaming_uri.is_some());
    assert!(rt.elements().into_iter().any(|e| e.key.as_deref() == Some("drawer-rename") && e.focused));
    rt.ime(Ime::Commit("Discarded title".into()));
    rt.frame(1.0 / 60.0);
    press(&mut rt, Key::Escape);
    assert!(rt.state.drawer.renaming_uri.is_none());
    assert_eq!(std::fs::read_to_string(&second).unwrap(), raw, "Esc cancels rename without touching disk");

    // Rename again and press Enter -> only the `title:` line changes; filename stays `second.md`.
    rt.update(move |s, tx| rubric_app::drawer::open_post_menu(s, at, tx));
    rt.frame(1.0 / 60.0);
    press(&mut rt, Key::Enter);
    rt.ime(Ime::Commit("Harbor fog".into()));
    rt.frame(1.0 / 60.0);
    press(&mut rt, Key::Enter);
    assert!(rt.state.drawer.renaming_uri.is_none());
    assert!(second.is_file(), "file name kept");
    let expected = "---\n# keep comment\ntitle: Harbor fog\ndate: 2026-11-19\nhide: [comments]\n---\n\nSecond body.\n";
    assert_eq!(std::fs::read_to_string(&second).unwrap(), expected);
    assert!(std::iter::from_fn(|| sent.try_recv().ok()).any(|m| m["method"] == "rubric/pages"));

    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn drawer_duplicate_delete_keep_and_esc_work_and_deleting_open_post_opens_newest_other() {
    let (mut rt, sent, dir, home, first, second) = site_runtime("s5-dup-del");
    let second_orig = std::fs::read_to_string(&second).unwrap();

    cmd_key(&mut rt, 'o', false);
    rt.frame(1.0 / 60.0);
    let pages_id = rt.state.pages_req.unwrap();
    let list = json!({
        "site": "Low Tide",
        "pages": [
            { "uri": rubric_app::state::file_uri(&home), "kind": "home", "title": "Low Tide", "draft": false },
            { "uri": rubric_app::state::file_uri(&first), "kind": "post", "title": "First post", "date": "2026-11-20", "draft": false },
            { "uri": rubric_app::state::file_uri(&second), "kind": "post", "title": "Second post", "date": "2026-11-19", "draft": true },
        ]
    });
    rubric_app::state::incoming(&mut rt.state, rubric_app::lsp::Incoming::Response { id: pages_id, result: Ok(list) });
    rt.frame(1.0 / 60.0);
    // Selection starts on open post `first`.
    let first_at = row_at(&rt, "First post");
    assert_eq!(rt.state.drawer.selected, first_at);

    // Move Up to Home: pages have no menu; Ctrl+Delete and Ctrl+D do nothing.
    rt.state.drawer.selected = row_at(&rt, "Low Tide");
    rt.key(KeyEvent { key: Key::Delete, mods: Mods { cmd: true, ctrl: true, ..Mods::default() } });
    rt.frame(1.0 / 60.0);
    assert!(!rubric_app::drawer::menu_open(&rt.state), "Home has no delete menu");
    cmd_key(&mut rt, 'd', false);
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.path, first, "Home is not duplicated");

    // Back to `first`, press Ctrl+Delete -> Published confirm panel, Keep focused.
    rt.state.drawer.selected = first_at;
    rt.key(KeyEvent { key: Key::Delete, mods: Mods { cmd: true, ctrl: true, ..Mods::default() } });
    rt.frame(1.0 / 60.0);
    assert!(rubric_app::drawer::menu_open(&rt.state));
    assert_eq!(rt.state.panels[0].id, rubric_app::drawer::POST_DELETE);
    assert_eq!(rt.state.panels[0].active_id(), Some("keep"));

    // Press Enter on Keep -> nothing deleted on disk.
    press(&mut rt, Key::Enter);
    assert!(!rubric_app::drawer::menu_open(&rt.state));
    assert!(first.is_file());

    // Open Delete… again and press Esc -> nothing deleted on disk, drawer stays open.
    rt.key(KeyEvent { key: Key::Delete, mods: Mods { cmd: true, ctrl: true, ..Mods::default() } });
    rt.frame(1.0 / 60.0);
    assert!(rubric_app::drawer::menu_open(&rt.state));
    press(&mut rt, Key::Escape);
    assert!(!rubric_app::drawer::menu_open(&rt.state));
    assert!(rt.state.drawer.open);
    assert!(first.is_file());

    // Press Ctrl+Delete, Down to Delete, Enter -> `first` moves to `.rubric/trash/`, newest other (`second`) opens!
    while sent.try_recv().is_ok() {}
    let first_bytes = std::fs::read_to_string(&first).unwrap();
    rt.key(KeyEvent { key: Key::Delete, mods: Mods { cmd: true, ctrl: true, ..Mods::default() } });
    rt.frame(1.0 / 60.0);
    press(&mut rt, Key::Down);
    assert_eq!(rt.state.panels[0].active_id(), Some("confirm-delete"));
    press(&mut rt, Key::Enter);

    assert!(!first.exists(), "deleted post removed from pages/posts");
    let trashed = dir.join(".rubric/trash/first.md");
    assert_eq!(std::fs::read_to_string(&trashed).unwrap(), first_bytes);
    assert_eq!(rt.state.path, second, "newest other post opened automatically");
    assert!(std::iter::from_fn(|| sent.try_recv().ok()).any(|m| m["method"] == "rubric/pages"));

    // Duplicate `second` with Ctrl+D -> creates `second-copy.md` as draft, opens it, closes drawer.
    rt.state.drawer.selected = row_at(&rt, "Second post");
    cmd_key(&mut rt, 'd', false);
    rt.frame(1.0 / 60.0);
    let copy = dir.join("pages/posts/second-copy.md");
    assert_eq!(rt.state.path, copy);
    assert!(copy.is_file());
    assert!(!rt.state.drawer.open);
    let copy_text = std::fs::read_to_string(&copy).unwrap();
    assert!(copy_text.contains("copy"));
    assert!(copy_text.contains("draft: true"));
    assert_eq!(std::fs::read_to_string(&second).unwrap(), second_orig);

    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn drawer_post_menu_stays_inside_drawer_for_first_and_last_row() {
    let (mut rt, _sent, dir, home, first, _second) = site_runtime("s5-menu-bounds");
    let mut pages = vec![json!({
        "uri": rubric_app::state::file_uri(&home),
        "kind": "home",
        "title": "Low Tide",
        "draft": false
    })];
    for i in 0..18 {
        let p = dir.join(format!("pages/posts/p{i:02}.md"));
        std::fs::write(&p, format!("---\ntitle: Post {i}\ndate: 2026-06-{:02}\n---\n\nBody.\n", 28 - i)).unwrap();
        pages.push(json!({
            "uri": rubric_app::state::file_uri(&p),
            "kind": "post",
            "title": format!("Post {i}"),
            "date": format!("2026-06-{:02}", 28 - i),
            "draft": false
        }));
    }
    let _ = first;

    cmd_key(&mut rt, 'o', false);
    rt.frame(1.0 / 60.0);
    let id = rt.state.pages_req.unwrap();
    rubric_app::state::incoming(&mut rt.state, rubric_app::lsp::Incoming::Response {
        id,
        result: Ok(json!({ "site": "Low Tide", "pages": pages })),
    });
    rt.frame(1.0 / 60.0);

    // The first post's row.
    let at = rubric_app::drawer::rows(&rt.state).iter().position(|e| e.kind == "post").unwrap();
    rt.update(move |s, tx| rubric_app::drawer::open_post_menu(s, at, tx));
    rt.frame(1.0 / 60.0);
    let first_rect = rt.elements().into_iter().find(|e| e.key.as_deref() == Some("panel-0")).expect("post menu drawn for first row").rect;
    assert!(first_rect[0] >= 0.0 && first_rect[0] + first_rect[2] <= rubric_app::drawer::WIDTH + 0.5, "first menu inside drawer X: {first_rect:?}");
    assert!(first_rect[1] >= rubric_app::TITLE && first_rect[1] + first_rect[3] <= rt.state.height + 0.5, "first menu inside drawer Y: {first_rect:?}");

    // The lowest post row the drawer shows, near its bottom: its menu flips above it.
    press(&mut rt, Key::Escape);
    settle(&mut rt);
    let visible_bottom = rt.state.height - 60.0;
    let (idx, row) = rubric_app::drawer::rows(&rt.state).iter().enumerate()
        .filter(|(_, e)| e.kind == "post")
        .filter_map(|(i, e)| rt.state.drawer.row_rects.get(&e.uri).map(|r| (i, *r)))
        .filter(|(_, r)| r[1] + r[3] <= visible_bottom)
        .max_by(|a, b| a.1[1].total_cmp(&b.1[1]))
        .expect("a post row near the drawer's bottom");
    rt.update(move |s, tx| rubric_app::drawer::open_post_menu(s, idx, tx));
    rt.frame(1.0 / 60.0);
    let last_rect = rt.elements().into_iter().find(|e| e.key.as_deref() == Some("panel-0")).expect("post menu drawn for last row").rect;
    assert!(last_rect[0] >= 0.0 && last_rect[0] + last_rect[2] <= rubric_app::drawer::WIDTH + 0.5, "last menu inside drawer X: {last_rect:?}");
    assert!(last_rect[1] >= rubric_app::TITLE && last_rect[1] + last_rect[3] <= rt.state.height + 0.5, "last menu inside drawer Y: {last_rect:?}");
    assert!(last_rect[1] + last_rect[3] <= row[1], "last row menu flips upward above row: {last_rect:?} {row:?}");

    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn unsaved_writing_kept_offers_open_and_discard_and_removes_kept_file_after_save() {
    let (mut rt, _sent, dir, _home, first, _second) = site_runtime("s5-unsaved-kept");
    let kept = rubric_app::state::unsaved_path(&first);
    std::fs::create_dir_all(kept.parent().unwrap()).unwrap();
    let rescued = "---\ntitle: First post\ndate: 2026-11-20\n---\n\nRescued words.\n";
    std::fs::write(&kept, rescued).unwrap();

    // Opening `first` detects the rescued file and shows `Unsaved writing kept` with Open and Discard.
    let first_clone = first.clone();
    rt.update(move |s, _| {
        let text = std::fs::read_to_string(&first_clone).unwrap();
        rubric_app::state::open_document(s, first_clone, text);
    });
    rt.frame(1.0 / 60.0);
    assert!(rt.state.unsaved_kept.is_some(), "the rescue is offered");
    let said = rubric_app::draft::line(&rt.state).expect("status line shows unsaved kept");
    assert_eq!(said.actions.len(), 2, "Open and Discard");

    // Click Open (action 0): replaces writing, keeps rescued file until saved.
    rt.update(|s, tx| rubric_app::draft::status_pressed(s, 0, tx));
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.edit.text, "Rescued words.\n");
    assert!(kept.is_file(), "kept file stays until writing is saved");
    assert_eq!(rubric_app::state::save_state(&rt.state), rubric_app::state::SaveState::Edited);

    // Save: writes post and removes kept file.
    cmd_key(&mut rt, 's', false);
    rt.frame(1.0 / 60.0);
    assert_eq!(std::fs::read_to_string(&first).unwrap(), rescued);
    assert!(!kept.exists(), "kept file removed once saved");

    // Re-create kept file, re-open `first`, and click Discard (action 1): deletes kept file without touching writing.
    std::fs::write(&kept, "---\ntitle: Stale\n---\n\nDrop me.\n").unwrap();
    let first_clone2 = first.clone();
    rt.update(move |s, _| {
        let text = std::fs::read_to_string(&first_clone2).unwrap();
        rubric_app::state::open_document(s, first_clone2, text);
    });
    rt.frame(1.0 / 60.0);
    assert!(rt.state.unsaved_kept.is_some());
    rt.update(|s, tx| rubric_app::draft::status_pressed(s, 1, tx));
    rt.frame(1.0 / 60.0);
    assert!(!kept.exists(), "Discard deletes kept file");
    assert_eq!(rt.state.edit.text, "Rescued words.\n", "Discard leaves writing untouched");
    assert!(rubric_app::draft::line(&rt.state).is_none());

    std::fs::remove_dir_all(&dir).unwrap();
}

// ---------------------------------------------------------------------------
// Shell, part 2 — Sitting 6: Sites and Cover
// ---------------------------------------------------------------------------

fn make_temp_site(root: &std::path::Path, dir_name: &str, site_name: &str, theme: &str, post_title: &str) -> PathBuf {
    let site = root.join(dir_name);
    std::fs::create_dir_all(site.join("pages/posts")).unwrap();
    std::fs::write(site.join("rubric.md"), format!("::: theme {theme}\n")).unwrap();
    std::fs::write(
        site.join("hugo.toml"),
        format!("# keep comment\nbaseURL = \"/\"\ntitle = \"{site_name}\"\n\n[params.rubric]\ntheme = \"{theme}\"\n"),
    ).unwrap();
    std::fs::write(
        site.join("pages/_index.md"),
        format!("---\n# home comment\ntitle: \"{site_name}\"\n---\n\nHome body.\n"),
    ).unwrap();
    std::fs::write(
        site.join("pages/posts/first.md"),
        format!("---\ntitle: \"{post_title}\"\ndate: 2026-06-12\n---\n\nBody of {post_title}.\n"),
    ).unwrap();
    site
}

#[test]
fn starting_with_nothing_picks_last_valid_site_or_opens_empty_sites_screen_without_back_button() {
    let root = std::env::temp_dir().join(format!("rubric-app-s6-start-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let cfg = root.join("config");
    std::fs::create_dir_all(&cfg).unwrap();

    // Empty list -> startup_site is None, State::open_sites draws empty Sites screen with no back button.
    assert_eq!(rubric_app::sites::startup_site(&[]), None);
    let mut s = State::open_sites(Vec::new(), Some(cfg.clone()));
    s.width = 1000.0;
    s.height = 700.0;
    let mut rt = Runtime::with_text(s, rubric_app::view, (1000.0, 700.0), Env::new(false, 1.0), rubric_app::fonts::text_system());
    rt.on_key = Some(rubric_app::editor::window_key);
    rt.frame(0.0);

    assert!(rt.state.sites.open);
    assert!(rt.find("sites-back").is_none(), "no back button when no site is open");
    assert!(rt.find("sites-empty-new").is_some(), "empty Sites screen shows New site");
    assert!(rt.find("sites-open-folder").is_some(), "empty Sites screen shows Open folder…");

    // Esc does nothing when no site is open.
    press(&mut rt, Key::Escape);
    assert!(rt.state.sites.open);

    // With a missing newest site and a valid older site, startup_site picks the valid site.
    let valid = make_temp_site(&root, "low-tide", "Low Tide", "paper", "Coast walk");
    let list = vec![
        rubric_app::sites::SiteRecord { path: root.join("gone"), name: "Gone".into(), opened: 200, publish: None },
        rubric_app::sites::SiteRecord { path: valid.clone(), name: "Low Tide".into(), opened: 100, publish: None },
    ];
    assert_eq!(rubric_app::sites::startup_site(&list), Some(valid));

    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn ctrl_shift_o_and_drawer_header_open_sites_arrows_move_and_choosing_site_saves_and_switches() {
    let root = std::env::temp_dir().join(format!("rubric-app-s6-switch-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let cfg = root.join("config");
    std::fs::create_dir_all(&cfg).unwrap();
    let site_a = make_temp_site(&root, "low-tide", "Low Tide", "paper", "Coast walk");
    let site_b = make_temp_site(&root, "kiln", "Kiln & Clay", "terminal", "Ash glaze");
    let post_a = site_a.join("pages/posts/first.md");

    let mut list = Vec::new();
    rubric_app::sites::upsert_site(&mut list, site_a.clone(), "Low Tide".into(), 200);
    rubric_app::sites::upsert_site(&mut list, site_b.clone(), "Kiln & Clay".into(), 100);
    rubric_app::sites::save_list(Some(&cfg), &list).unwrap();

    let (client, sent) = rubric_app::lsp::Client::recording();
    let mut s = State::open(post_a.clone(), std::fs::read_to_string(&post_a).unwrap());
    s.width = 1200.0;
    s.height = 800.0;
    s.sites.config_dir = Some(cfg.clone());
    s.page_url = Some("http://127.0.0.1:1415/".into());
    s.page_path = Some("/posts/first/".into());
    rubric_app::state::connected(&mut s, client);
    let switches = std::sync::Arc::new(std::sync::Mutex::new(Vec::<(Option<PathBuf>, PathBuf, u64)>::new()));
    let sw_rec = switches.clone();
    s.on_switch_site = Some(Box::new(move |old, new, site_gen| {
        sw_rec.lock().unwrap().push((old, new, site_gen));
    }));

    let mut rt = Runtime::with_text(s, rubric_app::view, (1200.0, 800.0), Env::new(false, 1.0), rubric_app::fonts::text_system());
    rt.poll = Some(rubric_app::state::poll);
    rt.on_key = Some(rubric_app::editor::window_key);
    rt.frame(0.0);
    while sent.try_recv().is_ok() {}

    // Make an unsaved edit in site A.
    rt.ime(Ime::Commit("Unsaved line.\n".into()));
    rt.frame(1.0 / 60.0);
    assert!(!std::fs::read_to_string(&post_a).unwrap().contains("Unsaved line."));

    // Open Sites via Ctrl+Shift+O: back button shows, page parked, tiles rendered.
    cmd_key(&mut rt, 'o', true);
    rt.frame(1.0 / 60.0);
    assert!(rt.state.sites.open);
    assert!(rt.find("sites-back").is_some(), "back button shows when returning to an open site");
    assert!(rt.find("site-tile-new").is_some());
    assert!(rt.find("site-tile-0").is_some());
    assert!(rt.find("site-tile-1").is_some());
    assert_eq!(rt.state.sites.selected, 1, "starts on current site (tile 0 -> slot 1)");
    // Open folder is an icon with its name in its tip; the New site tile is named, with no words.
    let open = rt.elements().into_iter().find(|e| e.role == "button" && e.label.as_deref() == Some("Open folder")).expect("Open folder");
    assert!(open.rect[2] <= 32.0, "an icon: {:?}", open.rect);
    let (words, _) = tip_of(&mut rt, "Open folder", [0.0, 0.0, 1200.0, 800.0]);
    assert!(!words.is_empty());
    let tile_new = rect_of(&rt, "site-tile-new");
    assert!(!rt.elements().iter().any(|e| e.role == "text" && e.rect[1] >= tile_new[1] + tile_new[3] && e.rect[1] < tile_new[1] + tile_new[3] + 40.0
        && e.rect[0] >= tile_new[0] && e.rect[0] < tile_new[0] + tile_new[2]), "nothing under the New site tile");

    // Esc closes Sites and returns to the post.
    press(&mut rt, Key::Escape);
    rt.frame(1.0 / 60.0);
    assert!(!rt.state.sites.open);
    assert!(editor_focused(&rt));

    // The Sites icon at the drawer's top also opens Sites.
    cmd_key(&mut rt, 'o', false);
    settle(&mut rt);
    assert!(rt.state.drawer.open);
    press_named(&mut rt, "Sites");
    assert!(rt.state.sites.open);
    assert!(!rt.state.drawer.open);

    // Arrow Right moves from slot 1 (Low Tide) to slot 2 (Kiln & Clay); Return switches site.
    press(&mut rt, Key::Right);
    assert_eq!(rt.state.sites.selected, 2);
    press(&mut rt, Key::Enter);
    rt.frame(1.0 / 60.0);

    assert!(!rt.state.sites.open);
    assert!(std::fs::read_to_string(&post_a).unwrap().contains("Unsaved line."), "saved open post before switching");
    assert!(rt.state.waiting_for_page);
    assert_eq!(rt.state.page_url, None, "old page_url cleared so new site loads even on same port");
    assert_eq!(rt.state.page_path, None);
    assert_eq!(rt.state.current_site, Some(std::fs::canonicalize(&site_b).unwrap()));
    let msgs: Vec<Value> = std::iter::from_fn(|| sent.try_recv().ok()).collect();
    assert!(msgs.iter().any(|m| m["method"] == "textDocument/didClose"), "didClose sent on old server");
    let rec = switches.lock().unwrap();
    assert_eq!(rec.len(), 1);
    assert_eq!(rec[0].0, Some(std::fs::canonicalize(&site_a).unwrap()));
    assert_eq!(rec[0].1, std::fs::canonicalize(&site_b).unwrap());
    assert_eq!(rec[0].2, 1);

    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn sites_tile_menu_has_no_rename_and_remove_and_sheets_work_without_touching_files_on_remove() {
    let root = std::env::temp_dir().join(format!("rubric-app-s6-ops-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let cfg = root.join("config");
    let non_site = root.join("notes-folder");
    std::fs::create_dir_all(&cfg).unwrap();
    std::fs::create_dir_all(&non_site).unwrap();
    let site_a = make_temp_site(&root, "low-tide", "Low Tide", "paper", "Coast walk");
    let site_b = make_temp_site(&root, "kiln", "Kiln & Clay", "terminal", "Ash glaze");

    let mut list = Vec::new();
    rubric_app::sites::upsert_site(&mut list, site_a.clone(), "Low Tide".into(), 200);
    rubric_app::sites::upsert_site(&mut list, site_b.clone(), "Kiln & Clay".into(), 100);
    rubric_app::sites::save_list(Some(&cfg), &list).unwrap();

    let mut s = State::open_sites(list, Some(cfg.clone()));
    s.width = 1200.0;
    s.height = 800.0;
    s.sites.default_parent = root.clone();
    let mut rt = Runtime::with_text(s, rubric_app::view, (1200.0, 800.0), Env::new(false, 1.0), rubric_app::fonts::text_system());
    rt.on_key = Some(rubric_app::editor::window_key);
    rt.frame(0.0);

    // 1. A tile's menu has no Rename: a site's name is set from the drawer.
    rt.update(|s, tx| rubric_app::sites::open_tile_menu(s, 0, tx));
    rt.frame(1.0 / 60.0);
    assert!(rubric_app::sites::menu_open(&rt.state));
    let ids: Vec<&str> = rt.state.panels[0].rows.iter().filter_map(|r| r.id()).collect();
    assert!(!ids.contains(&"rename") && ids.contains(&"show") && ids.contains(&"remove"), "{ids:?}");
    press(&mut rt, Key::Escape);
    rt.frame(1.0 / 60.0);

    // 2. Tile menu -> Remove from list drops site_b from sites.json and leaves every file in site_b untouched.
    let kiln_index_before = std::fs::read_to_string(site_b.join("pages/_index.md")).unwrap();
    rt.update(|s, tx| rubric_app::sites::open_tile_menu(s, 1, tx));
    rt.frame(1.0 / 60.0);
    press(&mut rt, Key::Down); // Remove from list (Show folder is first)
    press(&mut rt, Key::Enter);
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.sites.tiles.len(), 1);
    assert_eq!(rubric_app::sites::load_list(Some(&cfg)).len(), 1);
    assert_eq!(std::fs::read_to_string(site_b.join("pages/_index.md")).unwrap(), kiln_index_before, "Remove touches no file on disk");

    // 3. New site sheet detects an existing site ("Already a site" -> Open <name>).
    rt.update(|s, tx| rubric_app::sites::open_new_site_sheet(s, tx));
    rt.frame(1.0 / 60.0);
    rt.ime(Ime::Commit("Low Tide".into()));
    rt.frame(1.0 / 60.0);
    // Target is `<root>/low-tide`, which holds rubric.md: submitting opens that site, makes none.
    let made_before = std::fs::read_dir(&root).unwrap().count();
    rt.update(|s, tx| rubric_app::sites::submit_new_site(s, tx));
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.current_site, Some(std::fs::canonicalize(&site_a).unwrap()), "the site already there is opened");
    assert_eq!(std::fs::read_dir(&root).unwrap().count(), made_before, "no new folder");
    assert!(rt.state.sites.sheet.is_none());
    rt.update(|s, tx| rubric_app::sites::open(s, tx));
    rt.frame(1.0 / 60.0);

    // 4. Choosing a non-site folder shows "Not a Rubric site" with "Make a site here".
    let non_site_clone = non_site.clone();
    rt.update(move |s, tx| {
        rubric_app::sites::handle_folder_picked(s, rubric_app::sites::FolderPurpose::OpenFolder, non_site_clone, tx);
    });
    rt.frame(1.0 / 60.0);
    assert!(matches!(rt.state.sites.sheet, Some(rubric_app::sites::Sheet::NotASite { .. })));
    assert!(rt.find("sites-make-here").is_some());

    // 5. Manual folder fallback (when no portal answers) opens valid site on submit.
    rt.update(|s, tx| rubric_app::sites::open_manual_folder(s, rubric_app::sites::FolderPurpose::OpenFolder, tx));
    rt.frame(1.0 / 60.0);
    assert!(rt.find("sites-manual-folder").is_some());

    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn post_panel_cover_row_resolves_static_or_copies_image_and_falls_back_to_field_without_portal() {
    let root = std::env::temp_dir().join(format!("rubric-app-s6-cover-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let site = make_temp_site(&root, "coast-site", "Low Tide", "paper", "Walk");
    let static_img = site.join("static/images/cliff.jpg");
    std::fs::create_dir_all(static_img.parent().unwrap()).unwrap();
    std::fs::write(&static_img, b"jpg-bytes").unwrap();

    // Image inside `<site>/static/` strips `<site>/static` cleanly.
    assert_eq!(rubric_app::post::site_image_url(&site, &static_img).unwrap(), "/images/cliff.jpg");

    // Image outside `<site>/static/` copies into `<site>/static/images/` with a unique filename.
    let outside = root.join("cliff.jpg");
    std::fs::write(&outside, b"outside-jpg").unwrap();
    let copied_url = rubric_app::post::site_image_url(&site, &outside).unwrap();
    assert_eq!(copied_url, "/images/cliff-2.jpg");
    assert_eq!(std::fs::read(site.join("static/images/cliff-2.jpg")).unwrap(), b"outside-jpg");

    // Post panel includes the Cover row with `Change…` chip; fallback field edits `cover:`.
    let post_path = site.join("pages/posts/first.md");
    let mut s = State::open(post_path.clone(), std::fs::read_to_string(&post_path).unwrap());
    s.width = 1000.0;
    s.height = 700.0;
    let mut rt = Runtime::with_text(s, rubric_app::view, (1000.0, 700.0), Env::new(false, 1.0), rubric_app::fonts::text_system());
    rt.on_key = Some(rubric_app::editor::window_key);
    rt.frame(0.0);

    cmd_key(&mut rt, 'i', true);
    rt.frame(1.0 / 60.0);
    assert!(rubric_app::post::open(&rt.state));
    assert!(rt.state.panels[0].rows.iter().any(|r| r.id() == Some("cover")), "Post panel has Cover row");
    assert!(rt.find("row-post-cover").is_some());

    // Simulate fallback mode (when no XDG portal answers): Cover becomes a text field and updates front matter.
    rt.update(|s, tx| {
        s.cover_fallback = true;
        if let Some(mut p) = rubric_app::post::panel(s) {
            p.focus("cover");
            s.panels = vec![p];
            rubric_app::look::sync_field(s);
            rubric_app::look::give_field(s, tx);
        }
    });
    rt.frame(1.0 / 60.0);
    rt.ime(Ime::Commit("/images/cliff.jpg".into()));
    rt.frame(1.0 / 60.0);
    press(&mut rt, Key::Enter);
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.post.details().unwrap().cover.as_deref(), Some("/images/cliff.jpg"));
    assert!(rubric_app::state::full_text(&rt.state).contains("cover: /images/cliff.jpg"));
    assert!(rubric_app::post::quiet_text(&rt.state).unwrap().contains("cliff.jpg"));

    // With a portal: the post opened again, its details open.
    let mut s = State::open(post_path.clone(), std::fs::read_to_string(&post_path).unwrap());
    s.width = 1000.0;
    s.height = 700.0;
    let mut rt = Runtime::with_text(s, rubric_app::view, (1000.0, 700.0), Env::new(false, 1.0), rubric_app::fonts::text_system());
    rt.on_key = Some(rubric_app::editor::window_key);
    rt.frame(0.0);
    cmd_key(&mut rt, 'i', true);
    rt.frame(1.0 / 60.0);
    // The cover's change is an icon with its name in its tip; pressed, it asks for a file, and
    // with no portal to answer the row becomes a field.
    let change = rt.elements().into_iter().find(|e| e.role == "button" && e.label.as_deref() == Some("Change cover")).expect("Change cover");
    assert!(change.rect[2] <= 24.0 && change.text.is_none(), "an icon: {:?}", change.rect);
    let (tip, _) = tip_of(&mut rt, "Change cover", [0.0, 0.0, 1000.0, 700.0]);
    assert!(!tip.is_empty());
    press_named(&mut rt, "Change cover");
    assert!(rt.file_dialog().is_some(), "the icon asks for a cover");
    let dune = site.join("static/images/dune.jpg");
    std::fs::write(&dune, b"jpg-bytes").unwrap();
    rt.resolve_file_dialog(Some(dune)).unwrap();
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.post.details().and_then(|d| d.cover.as_deref()), Some("/images/dune.jpg"), "chosen cover written");

    std::fs::remove_dir_all(&root).unwrap();
}

/// `path` open in a 1000×700 window, a server connected, the caret at the end of the first empty
/// line after line `after`.
fn site_doc_on_empty_line(path: &std::path::Path, after: usize) -> (Runtime<State>, std::sync::mpsc::Receiver<Value>, u32) {
    let mut s = State::open(path.to_path_buf(), std::fs::read_to_string(path).unwrap());
    s.width = 1000.0;
    s.height = 700.0;
    let mut rt = Runtime::with_text(s, rubric_app::view, (1000.0, 700.0), Env::new(false, 1.0), rubric_app::fonts::text_system());
    rt.on_key = Some(rubric_app::editor::window_key);
    let (client, sent) = rubric_app::lsp::Client::recording();
    rubric_app::state::connected(&mut rt.state, client);
    let line = rt.state.edit.text.split('\n').enumerate().skip(after).find(|(_, l)| l.is_empty()).expect("an empty line").0 as u32;
    rt.update(|s, _| {
        let end = rubric_app::position::line_range(&s.edit.text, line).end;
        s.edit.set_caret(end);
    });
    rubric_app::state::moved(&mut rt.state);
    rt.frame(0.0);
    while sent.try_recv().is_ok() {}
    (rt, sent, line)
}

fn menu_ids(rt: &Runtime<State>) -> Vec<String> {
    rt.state.panels[0].rows.iter().filter_map(|r| r.id().map(str::to_string)).collect()
}

/// Tab on the caret's empty line, then Insert picture…: the chooser is asked for.
fn tab_insert_picture(rt: &mut Runtime<State>) {
    press(rt, Key::Tab);
    assert_eq!(top(rt).as_deref(), Some("insert-menu"));
    let ids = menu_ids(rt);
    assert_eq!(&ids[..2], ["insert", "picture"], "Insert part… stays first, the picture under it");
    press(rt, Key::Down);
    press(rt, Key::Enter);
    assert!(rt.state.panels.is_empty());
    assert!(rt.file_dialog().is_some(), "asks for a picture");
}

#[test]
fn insert_picture_copies_the_chosen_image_and_puts_it_on_the_empty_line() {
    let root = std::env::temp_dir().join(format!("rubric-app-insert-picture-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let site = make_temp_site(&root, "coast-site", "Low Tide", "paper", "Walk");
    std::fs::create_dir_all(site.join("static/images")).unwrap();
    let post = site.join("pages/posts/first.md");
    std::fs::write(&post, "---\ntitle: Walk\n---\n\nBefore.\n\nAfter.\n").unwrap();
    let outside = root.join("low tide.jpg");
    std::fs::write(&outside, b"jpg").unwrap();
    let after_before = |rt: &Runtime<State>| rt.state.edit.text.split('\n').position(|l| l == "Before.").unwrap();

    // Cancel: nothing written, the editor has the keys again.
    let (rt, _, _) = site_doc_on_empty_line(&post, 0);
    let after = after_before(&rt);
    let (mut rt, _sent, _) = site_doc_on_empty_line(&post, after);
    let before = rt.state.edit.text.clone();
    tab_insert_picture(&mut rt);
    assert_eq!(rt.file_dialog().unwrap().1.directory.as_deref(), Some(site.join("static/images").as_path()));
    rt.resolve_file_dialog(None).unwrap();
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.edit.text, before);
    assert!(editor_focused(&rt));

    // Chosen from outside the site: copied with no whitespace in its name, on the line, caret in `[]`.
    let (mut rt, sent, line) = site_doc_on_empty_line(&post, after);
    let version = rt.state.version;
    tab_insert_picture(&mut rt);
    rt.resolve_file_dialog(Some(outside.clone())).unwrap();
    rt.frame(1.0 / 60.0);
    assert_eq!(std::fs::read(site.join("static/images/low-tide.jpg")).unwrap(), b"jpg");
    let r = rubric_app::position::line_range(&rt.state.edit.text, line);
    assert_eq!(&rt.state.edit.text[r.clone()], "![](/images/low-tide.jpg)");
    assert_eq!(rt.state.edit.range(), (r.start + 2, r.start + 2));
    assert!(rt.state.version > version, "the change counts as an edit");
    assert!(std::iter::from_fn(|| sent.try_recv().ok()).any(|m| m["method"] == "textDocument/didChange"), "the server hears of it");
    assert!(editor_focused(&rt));

    // rubric.md also offers Insert picture… (e.g. for `::: author`).
    std::fs::write(site.join("rubric.md"), "::: theme paper\n\n").unwrap();
    let (mut rt, _sent, _) = site_doc_on_empty_line(&site.join("rubric.md"), 0);
    press(&mut rt, Key::Tab);
    assert_eq!(top(&rt).as_deref(), Some("insert-menu"));
    let ids = menu_ids(&rt);
    assert!(ids.contains(&"insert".to_string()) && ids.contains(&"picture".to_string()), "{ids:?}");

    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn clicking_low_down_on_a_blank_writing_page_focuses_editor_at_end_for_typing() {
    let mut rt = runtime("---\ntitle: Blank post\n---\n\n", 0);
    rt.frame(1.0 / 60.0);

    // Move focus to the title first, then click far below the single blank line in the writing pane.
    let (tx, ty) = rt.find("post-title").unwrap();
    rt.pointer_down(tx, ty);
    rt.pointer_up(tx, ty);
    rt.frame(1.0 / 60.0);
    assert!(title_focused(&rt));

    // Click low down inside the writing pane (y = 550, well below the empty body line).
    rt.pointer_down(250.0, 550.0);
    rt.pointer_up(250.0, 550.0);
    rt.frame(1.0 / 60.0);
    assert!(editor_focused(&rt), "clicking below the writing focuses the editor");

    rt.ime(Ime::Commit("First words.".into()));
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.edit.text, "First words.");

    // Clicking the quiet line still opens the Post panel (not hijacked by the writing pane press).
    let (qx, qy) = rt.find("post-quiet").unwrap();
    rt.pointer_down(qx, qy);
    rt.pointer_up(qx, qy);
    rt.frame(1.0 / 60.0);
    assert!(rubric_app::post::open(&rt.state));
}

// ── Sitting 7: zoom and the page's widths ──────────────────────────────────────────────────

#[test]
fn writing_and_page_zoom_step_up_down_reset_and_dim_the_ends() {
    use rubric_app::panel::Row;
    use rubric_app::toolbar::{PAGE_STEPS, PageZoom, WRITING_STEPS};

    let mut rt = runtime("---\ntitle: Zoom\n---\n\nThe path leaves St Dogmaels.\n", 0);
    rt.frame(1.0 / 60.0);

    // Open View popover.
    let (vx, vy) = rt.find("toolbar-view").unwrap();
    rt.pointer_down(vx, vy);
    rt.pointer_up(vx, vy);
    rt.frame(1.0 / 60.0);
    assert!(rubric_app::toolbar::view_open(&rt.state));

    let step_row = |rt: &Runtime<State>, id: &str| -> (String, bool, bool, bool) {
        rt.state.panels[0].rows.iter().find_map(|r| match r {
            Row::Step { id: rid, value, changed, can_dec, can_inc, .. } if rid == id => {
                Some((value.clone(), *changed, *can_dec, *can_inc))
            }
            _ => None,
        }).expect("stepper row")
    };

    // Walk writing zoom down to 80% (dimmed dec), then all the way up to 200% (dimmed inc), then reset.
    let cmd_key = |c: char, alt: bool| KeyEvent {
        key: Key::Command(c),
        mods: Mods { cmd: true, ctrl: true, alt, ..Mods::default() },
    };
    assert_eq!(step_row(&rt, "writing-zoom"), ("100%".into(), false, true, true));
    for &expected in &[90u16, 80, 80] {
        rt.key(cmd_key('-', false));
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.writing_zoom, expected);
    }
    assert_eq!(step_row(&rt, "writing-zoom"), ("80%".into(), true, false, true));

    // Clicking the dimmed `−` at 80% keeps View open and the zoom at 80%.
    let (wx, wy) = rt.find("row-view-writing-zoom-dec").unwrap();
    rt.pointer_down(wx, wy);
    rt.pointer_up(wx, wy);
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.writing_zoom, 80);
    assert!(rubric_app::toolbar::view_open(&rt.state), "clicking dimmed - at 80% must not close View");

    for &expected in &WRITING_STEPS[1..] {
        rt.key(cmd_key('=', false));
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.writing_zoom, expected);
    }
    rt.key(cmd_key('=', false));
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.writing_zoom, 200);
    assert_eq!(step_row(&rt, "writing-zoom"), ("200%".into(), true, true, false));

    // Clicking the dimmed `+` at 200% (L3) must keep the View popover open and leave zoom at 200%.
    let (px, py) = rt.find("row-view-writing-zoom-inc").unwrap();
    rt.pointer_down(px, py);
    rt.pointer_up(px, py);
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.writing_zoom, 200);
    assert!(rubric_app::toolbar::view_open(&rt.state), "clicking dimmed + must not close View");

    rt.key(cmd_key('0', false));
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.writing_zoom, 100);
    assert_eq!(step_row(&rt, "writing-zoom"), ("100%".into(), false, true, true));

    // Walk page zoom down to 25% (dimmed dec), then all the way up to 150% (dimmed inc), then reset.
    assert_eq!(step_row(&rt, "page-zoom"), ("100%".into(), false, true, true));
    for &expected in &[PageZoom::Fit, PageZoom::Percent(50), PageZoom::Percent(33), PageZoom::Percent(25), PageZoom::Percent(25)] {
        rt.key(cmd_key('-', true));
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.page_zoom, expected);
    }
    assert_eq!(step_row(&rt, "page-zoom"), ("25%".into(), true, false, true));

    // Clicking the dimmed `−` at 25% must also keep View open.
    let (mx, my) = rt.find("row-view-page-zoom-dec").unwrap();
    rt.pointer_down(mx, my);
    rt.pointer_up(mx, my);
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.page_zoom, PageZoom::Percent(25));
    assert!(rubric_app::toolbar::view_open(&rt.state), "clicking dimmed - must not close View");

    for &expected in &PAGE_STEPS[1..] {
        rt.key(cmd_key('=', true));
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.page_zoom, expected);
    }
    rt.key(cmd_key('=', true));
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.page_zoom, PageZoom::Percent(150));
    assert_eq!(step_row(&rt, "page-zoom"), ("150%".into(), true, true, false));

    // Clicking the dimmed `+` at 150% keeps View open and the page at 150%.
    let (gx, gy) = rt.find("row-view-page-zoom-inc").unwrap();
    rt.pointer_down(gx, gy);
    rt.pointer_up(gx, gy);
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.page_zoom, PageZoom::Percent(150));
    assert!(rubric_app::toolbar::view_open(&rt.state), "clicking dimmed + at 150% must not close View");

    rt.key(cmd_key('0', true));
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.page_zoom, PageZoom::Percent(100));
    assert_eq!(step_row(&rt, "page-zoom"), ("100%".into(), false, true, true));

    // Clicking the stepper's `+` button works and keeps View open.
    let (px, py) = rt.find("row-view-writing-zoom-inc").unwrap();
    rt.pointer_down(px, py);
    rt.pointer_up(px, py);
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.writing_zoom, 110);
    assert!(rubric_app::toolbar::view_open(&rt.state));
}

#[test]
fn writing_zoom_keeps_caret_anchored_in_view_on_a_long_post() {
    let mut body = String::new();
    for i in 0..80 {
        body.push_str(&format!("Paragraph {i} along the coast path with enough words to fill a full line.\n\n"));
    }
    let text = format!("---\ntitle: Long walk\n---\n\n{body}");
    let caret = body.find("Paragraph 45").unwrap();
    let mut rt = runtime(&text, caret);
    rt.frame(1.0 / 60.0);

    // Scroll so paragraph 45 sits cleanly near the middle of the writing pane.
    let initial_line = rt.text_line("editor", caret).expect("line at 100%");
    let pane_top = rt.state.pane[1];
    let pane_h = rt.state.pane[3];
    let desired_y = pane_top + pane_h * 0.45;
    let cur_scroll = (pane_top - rect_of(&rt, "writing-body")[1]).max(0.0);
    let init_scroll = (cur_scroll + initial_line.rect[1] + initial_line.rect[3] * 0.5 - desired_y).max(0.0);
    rt.update(|_, tx| tx.scroll_to_y("writing", init_scroll));
    rt.frame(1.0 / 60.0);
    rt.frame(1.0 / 60.0);

    let caret_screen_y = |rt: &Runtime<State>| -> f32 {
        let l = rt.text_line("editor", caret).unwrap();
        l.rect[1] + l.rect[3] * 0.5
    };
    let anchor_y = caret_screen_y(&rt);
    assert!((anchor_y - desired_y).abs() < 6.0, "pre-zoom caret near target: {anchor_y} vs {desired_y}");

    // Zoom in and out with the keys, the writing focused, as the writer does: after one frame
    // the caret is where it was on screen.
    assert!(editor_focused(&rt));
    let steps: [(char, u16); 8] = [('=', 110), ('=', 125), ('=', 150), ('=', 175), ('-', 150), ('-', 125), ('-', 110), ('-', 100)];
    for (ch, want) in steps {
        rt.key(KeyEvent { key: Key::Command(ch), mods: Mods { cmd: true, ..Mods::default() } });
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.writing_zoom, want, "Ctrl+{ch} steps the writing zoom");
        let y = caret_screen_y(&rt);
        assert!((y - anchor_y).abs() < 8.0, "at {want}% after one frame the caret moved: {y} vs anchor {anchor_y}");
    }
}

#[test]
fn writing_zoom_at_125_percent_keeps_same_words_per_line_and_updates_in_one_frame() {
    use rubric_app::lsp::Incoming;
    let body = "The path leaves St Dogmaels behind a row of garages and does not announce itself by the first stile the estuary is already below.\n\n::: new: tide table\n:::\n\n::: a quote";
    let text = format!("---\ntitle: Three days on the coast path\ndate: 2026-06-12\n---\n\n{body}");
    let caret = body.len();
    let mut s = State::open(PathBuf::from("/tmp/zoom-col.md"), text);
    s.edit.set_caret(caret);
    s.split = 1.0; // Writing-only at 1400 wide so 540 * 1.25 = 675 pt fits with room to spare.
    s.width = 1400.0;
    s.height = 900.0;
    let (client, sent) = rubric_app::lsp::Client::recording();
    rubric_app::state::connected(&mut s, client);
    let mut rt = Runtime::with_text(s, rubric_app::view, (1400.0, 900.0), Env::new(false, 1.0), rubric_app::fonts::text_system());
    rt.on_key = Some(rubric_app::editor::window_key);
    rt.frame(0.0);
    rt.frame(1.0 / 60.0);
    // Deliver a ghost pick for `::: a quote`.
    let ask_id = std::iter::from_fn(|| sent.try_recv().ok())
        .find(|m| m["method"] == "textDocument/inlineCompletion")
        .unwrap()["id"].as_i64().unwrap();
    rt.update(|s, _| {
        rubric_app::state::incoming(s, Incoming::Response {
            id: ask_id,
            result: Ok(serde_json::json!({ "items": [{ "insertText": "::: quote", "rubric": { "show": "Quote", "acts": true } }] })),
        });
    });
    rt.frame(1.0 / 60.0);

    let rect_of = |rt: &Runtime<State>, key: &str| -> [f32; 4] {
        rt.elements().into_iter().find(|e| e.key.as_deref() == Some(key)).unwrap_or_else(|| panic!("no element {key}")).rect
    };
    // Measure first wrapped line byte break, draft edge box, title height, and ghost position at 100%.
    let line0_100 = rt.text_line("editor", 0).expect("line 0 at 100%");
    let title_100 = rect_of(&rt, "post-title");
    let ghost_100 = rect_of(&rt, "ghost");
    let edge_100 = rect_of(&rt, "draft-edge-2");

    // Step writing zoom to 125% (110% then 125%) and check after a SINGLE frame!
    rt.update(|s, tx| {
        rubric_app::state::set_writing_zoom(s, 125, Some(tx));
    });
    rt.frame(1.0 / 60.0);

    let line0_125 = rt.text_line("editor", 0).expect("line 0 at 125%");
    let title_125 = rect_of(&rt, "post-title");
    let ghost_125 = rect_of(&rt, "ghost");
    let edge_125 = rect_of(&rt, "draft-edge-2");

    // Same words on line 0 (exact same wrap break byte at 125% as at 100%).
    assert_eq!(line0_125.next, line0_100.next, "125% column wraps at the same word boundary as 100%");
    assert!((title_125[3] / title_100[3] - 1.25).abs() < 0.08, "title scaled ~1.25x: {} -> {}", title_100[3], title_125[3]);
    // Zero frames at the old size: ghost and draft edge already moved to 125% coordinates on Frame 1!
    assert!(ghost_125[1] > ghost_100[1] + 15.0, "ghost moved on the very first frame: {} -> {}", ghost_100[1], ghost_125[1]);
    assert!(edge_125[1] > edge_100[1] + 5.0 && edge_125[3] > edge_100[3] + 2.0,
        "draft edge updated on the very first frame: {edge_100:?} -> {edge_125:?}");
}

#[test]
fn page_sheet_for_every_step_and_width_in_a_narrow_and_a_wide_pane() {
    use rubric_app::state::{SHEET_PAD, page_sheet};
    use rubric_app::toolbar::{DESKTOP_WIDTH, PAGE_STEPS, PHONE_WIDTH, PageWidth, PageZoom};

    let mut s = State::open(PathBuf::from("/tmp/sheet.md"), "---\ntitle: Sheet\n---\n\nBody.\n".into());
    for pane in [[703.0, 40.0, 697.0, 860.0], [6.0, 40.0, 1394.0, 860.0], [503.0, 40.0, 300.0, 660.0]] {
        for width in [PageWidth::Desktop, PageWidth::Phone] {
            let base = if width == PageWidth::Phone { PHONE_WIDTH } else { DESKTOP_WIDTH };
            for &zoom in PAGE_STEPS {
                s.page_width = width;
                s.page_zoom = zoom;
                let sheet = page_sheet(&s, pane);
                let at = format!("{zoom:?} {width:?} in {pane:?}");
                assert_eq!(sheet.rect, pane, "the view is the pane at every step: {at}");
                let pct = match zoom {
                    PageZoom::Fit => None,
                    PageZoom::Percent(p) => Some(p as f32 / 100.0),
                };
                match (width, pct) {
                    (PageWidth::Desktop, Some(p)) if p >= 1.0 => {
                        assert_eq!(sheet.frame, (0.0, 1.0), "Desktop at 100% and over fills the view: {at}");
                        assert!((sheet.zoom - p as f64).abs() < 1e-6, "and zooms it: {at}");
                    }
                    (_, Some(p)) => {
                        assert_eq!(sheet.frame, (base, p), "the page at its own width, scaled: {at}");
                        assert_eq!(sheet.zoom, 1.0, "the view never zoomed: {at}");
                    }
                    (_, None) => {
                        let fit = ((pane[2] - 2.0 * SHEET_PAD) / base).min(1.0);
                        assert_eq!(sheet.frame, (base, fit), "Fit fills the pane less its pad, never over 100%: {at}");
                        assert_eq!(sheet.zoom, 1.0, "{at}");
                    }
                }
            }
        }
    }
    // Fit has no 50% floor: a 300-point pane draws the desktop page at a fifth of its size.
    s.page_width = PageWidth::Desktop;
    s.page_zoom = PageZoom::Fit;
    assert!(page_sheet(&s, [0.0, 40.0, 300.0, 660.0]).frame.1 < 0.25);
}

#[test]
fn a_step_under_100_never_zooms_the_web_view_and_the_frame_goes_first() {
    use rubric_app::page::PageCmd;
    use rubric_app::toolbar::{PAGE_STEPS, PageWidth, PageZoom};

    let mut rt = runtime("---\ntitle: Steps\n---\n\nBody.\n", 0);
    rt.frame(1.0 / 60.0);
    for width in [PageWidth::Desktop, PageWidth::Phone] {
        rt.update(|s, tx| {
            rubric_app::state::set_page_zoom(s, PageZoom::Percent(150), tx.scale());
            rubric_app::state::set_page_width(s, width, tx.scale());
        });
        // Down every step and back up, each one checked against what was sent.
        let order: Vec<PageZoom> = PAGE_STEPS.iter().rev().chain(PAGE_STEPS.iter()).copied().collect();
        for zoom in order {
            let size = rt.state.page_size.get();
            let mut cmds = Vec::new();
            rt.update(|s, tx| {
                s.page_zoom = PageZoom::Percent(1); // any other, so the step is taken
                cmds = rubric_app::state::set_page_zoom(s, zoom, tx.scale());
            });
            let framed = width == PageWidth::Phone || !matches!(zoom, PageZoom::Percent(p) if p >= 100);
            for c in &cmds {
                if let PageCmd::Zoom(z) = c {
                    assert!(!framed || *z == 1.0, "{zoom:?} {width:?} sent Zoom({z})");
                }
                assert!(!matches!(c, PageCmd::Size { .. }), "{zoom:?} {width:?}: a step never sizes the page");
            }
            assert_eq!(rt.state.page_size.get(), size);
            if framed {
                assert_eq!(rt.state.page_zoom_sent.get(), 1.0, "{zoom:?} {width:?}");
                assert!(rt.state.page_frame_sent.get().0 > 0.0, "{zoom:?} {width:?}: in the frame");
            } else {
                assert_eq!(rt.state.page_frame_sent.get(), (0.0, 1.0), "{zoom:?}: the frame fills the view");
            }
            // Into the frame from a zoomed view: the frame is set before the zoom goes to 1.
            let frame_at = cmds.iter().position(|c| matches!(c, PageCmd::Frame { .. }));
            let zoom_at = cmds.iter().position(|c| matches!(c, PageCmd::Zoom(_)));
            if let (Some(f), Some(z)) = (frame_at, zoom_at) {
                assert!(f < z, "{zoom:?} {width:?}: {cmds:?}");
            }
        }
    }
}

#[test]
fn ctrl_wheel_pulls_the_page_back_between_25_and_100_and_is_not_kept() {
    use rubric_app::page::PageCmd;
    use rubric_app::toolbar::PageZoom;

    let dir = std::env::temp_dir().join(format!("rubric-wheel-zoom-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut s = State::open(PathBuf::from("/tmp/wheel.md"), "---\ntitle: Wheel\n---\n\nBody.\n".into());
    s.look = rubric_app::theme::Look::load(Some(dir.clone()), None, None);
    let mut rt = Runtime::with_text(s, rubric_app::view, (1400.0, 900.0), Env::new(false, 1.0), rubric_app::fonts::text_system());
    rt.on_key = Some(rubric_app::editor::window_key);
    rt.frame(0.0);
    rt.frame(1.0 / 60.0);
    let shown = |rt: &Runtime<State>| rubric_app::state::page_zoom_shown(&rt.state);
    rt.update(|s, tx| {
        rubric_app::state::set_page_zoom(s, PageZoom::Percent(50), tx.scale());
    });
    let size = rt.state.page_size.get();

    // One notch down: a little smaller, around the pointer, the view where it was.
    let wheel = |rt: &mut Runtime<State>, steps: f64| {
        let mut cmds = Vec::new();
        rt.update(|s, _| cmds = rubric_app::state::page_wheel_zoom(s, steps, (1000.0, 400.0)));
        cmds
    };
    let cmds = wheel(&mut rt, 1.0);
    let (w, scale) = rt.state.page_frame_sent.get();
    assert_eq!(w, 1200.0);
    assert!(scale < 0.5 && scale > 0.4, "{scale}");
    assert!(
        cmds.iter().any(|c| matches!(c, PageCmd::Frame { anchor: Some((x, y)), .. } if (*x - (1000.0 - 703.0)).abs() < 1e-3 && (*y - 360.0).abs() < 1e-3)),
        "the pointer, in the view, goes with it: {cmds:?}"
    );
    assert_eq!(rt.state.page_size.get(), size, "the page keeps its size");
    assert_eq!(shown(&rt), PageZoom::Percent(50), "the stepper names the nearest step");
    assert_eq!(rt.state.page_zoom, PageZoom::Percent(50), "the step pressed is kept");

    // Many notches down: it stops at 25%.
    wheel(&mut rt, 40.0);
    assert_eq!(rt.state.page_frame_sent.get().1, 0.25);
    assert_eq!(shown(&rt), PageZoom::Percent(25));
    assert!(wheel(&mut rt, 1.0).is_empty(), "nothing under 25%");

    // A step pressed from there goes from the nearest step.
    rt.update(|s, tx| { rubric_app::state::step_page_zoom(s, 1, tx.scale()); });
    assert_eq!(rt.state.page_zoom, PageZoom::Percent(33));
    assert_eq!(rt.state.page_free, None);

    // Up past 100%: it lands on 100%, and the wheel goes no further.
    wheel(&mut rt, -40.0);
    assert_eq!(rt.state.page_zoom, PageZoom::Percent(100));
    assert_eq!(rt.state.page_frame_sent.get(), (0.0, 1.0));
    assert_eq!(rt.state.page_zoom_sent.get(), 1.0);
    assert!(wheel(&mut rt, -1.0).is_empty(), "nothing over 100%");

    // Not kept across starts: the last step pressed is.
    wheel(&mut rt, 3.0);
    let mut next = State::open(PathBuf::from("/tmp/wheel.md"), "x".into());
    rubric_app::state::load_saved_zooms(&mut next, Some(&dir));
    assert_eq!(next.page_zoom, PageZoom::Percent(33));
    assert_eq!(next.page_free, None);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn zooms_persist_in_app_json_and_width_resets_to_desktop_at_start() {
    use rubric_app::toolbar::{PageWidth, PageZoom};

    let dir = std::env::temp_dir().join(format!("rubric-zoom-persist-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    let mut s = State::open(PathBuf::from("/tmp/z.md"), "---\ntitle: Z\n---\n\nHi.\n".into());
    s.look = rubric_app::theme::Look::load(Some(dir.clone()), None, None);
    let mut rt = Runtime::with_text(s, rubric_app::view, (1000.0, 700.0), Env::new(false, 1.0), rubric_app::fonts::text_system());
    rt.on_key = Some(rubric_app::editor::window_key);
    rt.frame(0.0);

    // Change writing zoom to 150%, page zoom to Fit, and width to Phone.
    rt.update(|s, tx| {
        rubric_app::state::set_writing_zoom(s, 150, Some(tx));
        rubric_app::state::set_page_zoom(s, PageZoom::Fit, tx.scale());
        rubric_app::state::set_page_width(s, PageWidth::Phone, tx.scale());
    });

    // Next start loads zooms back from app.json, while width starts Desktop.
    let mut next = State::open(PathBuf::from("/tmp/z.md"), "---\ntitle: Z\n---\n\nHi.\n".into());
    rubric_app::state::load_saved_zooms(&mut next, Some(&dir));
    assert_eq!(next.writing_zoom, 150);
    assert_eq!(next.page_zoom, PageZoom::Fit);
    assert_eq!(next.page_width, PageWidth::Desktop, "width always starts Desktop");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn ctrl_alt_equals_over_the_page_reaches_the_app_and_zooms_the_page() {
    use rubric_app::toolbar::PageZoom;

    let mut rt = runtime("---\ntitle: Keys\n---\n\nBody.\n", 0);
    rt.frame(1.0 / 60.0);
    // Simulate pointer click in the page so the page holds keys.
    rt.update(|s, _| {
        rubric_app::state::page_pressed(s);
    });
    assert!(rt.state.page_has_keys);

    let ev = KeyEvent {
        key: Key::Command('='),
        mods: Mods { cmd: true, ctrl: true, alt: true, ..Mods::default() },
    };
    // `window_chord` forwards Ctrl+Alt+= from the GTK page handler back to the app.
    assert!(rubric_app::toolbar::window_chord(&ev));
    rt.update(|s, tx| {
        s.page_has_keys = false;
        tx.send_key(ev.clone());
    });
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.page_zoom, PageZoom::Percent(125));
    assert!((rt.state.page_zoom_sent.get() - 1.25).abs() < 1e-4);
}

#[test]
fn view_and_drawer_slides_hold_in_phone_width_and_zoomed_out_page() {
    use rubric_app::toolbar::{DESKTOP_WIDTH, PHONE_WIDTH, PageWidth, PageZoom};

    let mut s = State::open(PathBuf::from("/tmp/slide.md"), "---\ntitle: Slide\n---\n\nBody.\n".into());
    s.width = 1400.0;
    s.height = 900.0;
    let mut rt = Runtime::with_text(s, rubric_app::view, (1400.0, 900.0), Env::new(false, 1.0), rubric_app::fonts::text_system());
    rt.on_key = Some(rubric_app::editor::window_key);
    rt.frame(0.0);
    rt.frame(1.0 / 60.0);
    // Each frame of a slide: the view is never zoomed and the frame never changes mid-slide.
    let slide = |rt: &mut Runtime<State>, frame: (f32, f32), check: &dyn Fn(&Runtime<State>, [f32; 4])| {
        for _ in 0..120 {
            let more = rt.frame(1.0 / 60.0);
            let rect = rt.presented("page").expect("the page element").0;
            rubric_app::state::page_presented(&rt.state, rect, 1.0);
            assert_eq!(rt.state.page_zoom_sent.get(), 1.0);
            if rt.state.view_slide.get().is_some() {
                assert_eq!(rt.state.page_frame_sent.get(), frame, "the frame holds until rest");
            }
            check(rt, rect);
            if !more && rt.state.view_slide.get().is_none() {
                break;
            }
        }
    };

    // Phone width: the 390-point page in its frame; Ctrl+1 -> Ctrl+3 glides and lands on the pane.
    rt.update(|s, tx| {
        rubric_app::state::set_page_width(s, PageWidth::Phone, tx.scale());
    });
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.page_frame_sent.get(), (PHONE_WIDTH, 1.0));
    cmd_key(&mut rt, '3', false);
    slide(&mut rt, (PHONE_WIDTH, 1.0), &|_, _| {});
    assert_eq!(rt.state.page_size.get(), Some((1394, 860)));
    assert_eq!(rect_of(&rt, "page")[0], 6.0);

    // The drawer in page-only Phone width: the page slides right off it, as at 100%, never back.
    cmd_key(&mut rt, 'o', false);
    let last = std::cell::Cell::new(6.0);
    slide(&mut rt, (PHONE_WIDTH, 1.0), &|_, r| {
        assert!(r[0] >= last.get() && r[0] <= 300.0, "x={} after {}", r[0], last.get());
        last.set(r[0]);
    });
    assert_eq!(rt.state.page_size.get(), Some((1100, 860)));
    assert_eq!(rect_of(&rt, "page")[0], 300.0);

    // Desktop Fit: page-only is the whole 1200 points; Ctrl+1 slides at that and lands once on
    // the 697-point pane with the page at 665/1200.
    press(&mut rt, Key::Escape);
    slide(&mut rt, (PHONE_WIDTH, 1.0), &|_, _| {});
    rt.update(|s, tx| {
        rubric_app::state::set_page_width(s, PageWidth::Desktop, tx.scale());
        rubric_app::state::set_page_zoom(s, PageZoom::Fit, tx.scale());
    });
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.page_frame_sent.get(), (DESKTOP_WIDTH, 1.0));
    cmd_key(&mut rt, '1', false);
    slide(&mut rt, (DESKTOP_WIDTH, 1.0), &|_, _| {});
    assert_eq!(rt.state.page_size.get(), Some((697, 860)));
    assert_eq!(rect_of(&rt, "page")[0], 703.0);
    let (w, scale) = rt.state.page_frame_sent.get();
    assert_eq!(w, DESKTOP_WIDTH);
    assert!((scale - 665.0 / 1200.0).abs() < 1e-3, "{scale}");
}

// ===========================================================================
// Sitting 8: Settings window, Jev key file, Site settings, and drawer foot
// ===========================================================================

fn settings_runtime(cfg: &std::path::Path, env_key: bool) -> Runtime<rubric_app::settings::SettingsState> {
    let mut rt = Runtime::with_text(
        rubric_app::settings::SettingsState::for_config(Some(cfg.to_path_buf()), env_key),
        rubric_app::settings::view,
        (rubric_app::settings::WINDOW_WIDTH, rubric_app::settings::WINDOW_HEIGHT),
        Env::new(false, 1.0),
        rubric_app::fonts::text_system(),
    );
    rt.on_key = Some(rubric_app::settings::key);
    rt.frame(0.0);
    rt.frame(1.0 / 60.0);
    rt
}

/// `named`, in the Settings window.
fn settings_named(rt: &Runtime<rubric_app::settings::SettingsState>, name: &str) -> Option<(f32, f32)> {
    rt.elements().into_iter()
        .find(|e| !e.exiting && e.role == "button" && e.label.as_deref() == Some(name))
        .map(|e| (e.rect[0] + e.rect[2] / 2.0, e.rect[1] + e.rect[3] / 2.0))
}

fn press_settings_named(rt: &mut Runtime<rubric_app::settings::SettingsState>, name: &str) {
    let (x, y) = settings_named(rt, name).unwrap_or_else(|| panic!("{name} is drawn"));
    rt.pointer_move(x, y);
    rt.frame(1.0 / 60.0);
    rt.pointer_down(x, y);
    rt.frame(1.0 / 60.0);
    rt.pointer_up(x, y);
    rt.frame(1.0 / 60.0);
}

#[test]
fn settings_lists_every_tool_the_server_names_and_a_missing_one_takes_no_press() {
    let dir = config("s10-tools");
    let mut rt = settings_runtime(&dir, false);
    open_drafting(&mut rt);
    let asked = std::rc::Rc::new(std::cell::RefCell::new(Vec::<String>::new()));
    let a = asked.clone();
    rt.update(move |s, _| {
        // Three tools, as a server that knows more would name them; the app has no list of its own.
        s.tools = rubric_app::draft::Tool::list(&json!([
            { "name": "claude", "label": "Claude Code", "version": "2.1.0" },
            { "name": "codex", "label": "Codex", "version": "0.9.0" },
            { "name": "antigravity", "label": "Antigravity", "version": null }
        ]));
        s.on_tool_models = Some(Box::new(move |h| a.borrow_mut().push(h)));
    });
    rt.frame(1.0 / 60.0);
    for name in ["claude", "codex", "antigravity"] {
        assert!(rt.find(&format!("settings-tool-{name}")).is_some(), "a row for {name}");
    }
    click_settings(&mut rt, "settings-tool-antigravity");
    assert!(asked.borrow().is_empty(), "a tool not installed takes no press");
    click_settings(&mut rt, "settings-tool-codex");
    assert_eq!(*asked.borrow(), vec!["codex".to_string()], "its models asked for");
    assert_eq!((rt.state.harness.as_str(), rt.state.shown.as_deref()), ("claude", Some("codex")), "looked at, not chosen");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_keys_and_the_folders_icons_show_change_and_remove() {
    let dir = config("s10-key-icons");
    rubric_app::settings::write_jev_key_file(&dir, "jev_secret_test_key_a91f").unwrap();
    let mut rt = settings_runtime(&dir, false);
    // Each icon has a tip, its name.
    for name in ["Show key", "Change key", "Remove key", "Change folder"] {
        let (x, y) = settings_named(&rt, name).unwrap_or_else(|| panic!("{name} is drawn"));
        rt.pointer_move(x, y);
        for _ in 0..40 {
            rt.frame(1.0 / 60.0);
        }
        assert_eq!(rt.state.tips.over.as_ref().map(|(_, t)| t.text()).as_deref(), Some(name), "{name} has its tip");
        rt.pointer_move(1.0, 1.0);
        for _ in 0..20 {
            rt.frame(1.0 / 60.0);
        }
    }
    press_settings_named(&mut rt, "Show key");
    assert!(rt.state.key_revealed);
    press_settings_named(&mut rt, "Hide key");
    assert!(!rt.state.key_revealed);
    press_settings_named(&mut rt, "Remove key");
    assert!(rt.state.key_removing);
    assert!(rubric_app::settings::jev_key_path(&dir).exists(), "the Remove step writes nothing");
    rt.key(KeyEvent { key: Key::Escape, mods: Mods::default() });
    rt.frame(1.0 / 60.0);
    assert!(!rt.state.key_removing);
    press_settings_named(&mut rt, "Change key");
    assert!(rt.state.key_editing);
    // Beside the key being typed, the eye is the field's height and takes its own press.
    let eye = rt.elements().into_iter().find(|e| e.role == "button" && e.label.as_deref() == Some("Show key")).expect("Show key");
    let field = rt.elements().into_iter().find(|e| e.key.as_deref() == Some("settings-jev-input")).expect("the key's field");
    let boxed = rt.elements()[field.parent.expect("the field's box")].rect;
    assert_eq!(eye.rect[3], boxed[3], "as tall as the field: {:?} {boxed:?}", eye.rect);
    press_settings_named(&mut rt, "Show key");
    assert!(rt.state.key_revealed);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn settings_has_one_size_that_holds_every_state() {
    use rubric_app::settings::{WINDOW_HEIGHT, WINDOW_WIDTH};
    let dir = config("s10-settings-size");
    rubric_app::settings::write_jev_key_file(&dir, "jev_secret_test_key_a91f").unwrap();
    let mut rt = settings_runtime(&dir, false);
    // Vim keys on: the row with its `Edit…` is as tall as with it off.
    let vim_row = |rt: &Runtime<rubric_app::settings::SettingsState>| rt.elements().into_iter().find(|e| e.key.as_deref() == Some("settings-vim-row")).unwrap().rect[3];
    let off = vim_row(&rt);
    rt.update(|s, _| s.vim = true);
    rt.frame(1.0 / 60.0);
    assert_eq!(vim_row(&rt), off);
    let fits = |rt: &mut Runtime<rubric_app::settings::SettingsState>, what: &str| {
        rt.frame(1.0 / 60.0);
        let body = rt.elements().into_iter().find(|e| e.key.as_deref() == Some("settings-body")).unwrap().rect;
        eprintln!("{what}: body ends at {}", body[1] + body[3]);
        assert!(body[1] + body[3] <= WINDOW_HEIGHT + 0.5, "{what}: the body ({body:?}) fits in {WINDOW_HEIGHT}");
    };
    fits(&mut rt, "resting");
    // Every state below with the drafter's chooser open, the tallest it gets.
    open_drafting(&mut rt);
    fits(&mut rt, "the chooser open");
    rt.update(|s, tx| rubric_app::settings::start_remove_key(s, tx));
    fits(&mut rt, "the Remove step");
    rt.update(|s, tx| rubric_app::settings::keep_key(s, tx));
    rt.update(|s, tx| rubric_app::settings::start_change_key(s, tx));
    fits(&mut rt, "changing the key");
    rt.update(|s, _| {
        s.key_editing = false;
        s.folder_editing = true;
        s.folder_error = Some("x".into());
    });
    fits(&mut rt, "a refused folder");
    assert_eq!(WINDOW_WIDTH, 540.0);
    let _ = std::fs::remove_dir_all(&dir);
}

fn s8_connected_rt(text: &str) -> (Runtime<State>, std::sync::mpsc::Receiver<Value>) {
    let (client, sent) = rubric_app::lsp::Client::recording();
    let mut rt = runtime(text, 0);
    rt.update(move |s, _| rubric_app::state::connected(s, client));
    rt.frame(1.0 / 60.0);
    (rt, sent)
}

/// Types `text` a key at a time (a secure field takes keys, not input-method commits).
fn type_settings(rt: &mut Runtime<rubric_app::settings::SettingsState>, text: &str) {
    for ch in text.chars() {
        rt.key(KeyEvent { key: Key::Text(ch.to_string()), mods: Mods::default() });
    }
    rt.frame(1.0 / 60.0);
}

/// Opens the drafter's chooser under Drafting's line, as `Change…` does.
fn open_drafting(rt: &mut Runtime<rubric_app::settings::SettingsState>) {
    click_settings(rt, "settings-drafting-change");
    assert!(rt.state.drafting_open);
}

fn click_settings(rt: &mut Runtime<rubric_app::settings::SettingsState>, key: &str) {
    let (x, y) = rt.find(key).unwrap_or_else(|| panic!("no element {key:?}"));
    rt.pointer_down(x, y);
    rt.frame(1.0 / 60.0);
    rt.pointer_up(x, y);
    rt.frame(1.0 / 60.0);
}

#[test]
fn settings_persists_theme_system_markdown_and_new_sites_in_and_restores_on_start() {
    use rubric_app::markdown::MarkdownMode;
    use rubric_app::settings::{self, ThemeChoice};
    let dir = config("s8-persist");
    let mut rt = settings_runtime(&dir, false);
    let themes_seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::<ThemeChoice>::new()));
    let md_seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::<MarkdownMode>::new()));
    let folder_seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::<PathBuf>::new()));
    {
        let ts = themes_seen.clone();
        let ms = md_seen.clone();
        let fs = folder_seen.clone();
        rt.update(|s, _| {
            s.on_theme = Some(Box::new(move |c| ts.lock().unwrap().push(c)));
            s.on_markdown = Some(Box::new(move |m| ms.lock().unwrap().push(m)));
            s.on_new_sites_in = Some(Box::new(move |p| fs.lock().unwrap().push(p)));
        });
    }
    rt.frame(1.0 / 60.0);

    // Choose System theme, flip system dark -> Ink, flip light -> Paper.
    click_settings(&mut rt, "settings-theme-system");
    assert!(rt.state.look.follow_system);
    assert_eq!(rt.state.look.name, "paper");
    rt.set_system_dark(true);
    rt.frame(1.0 / 60.0);
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.look.name, "ink", "System follows dark mode");
    rt.set_system_dark(false);
    rt.frame(1.0 / 60.0);
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.look.name, "paper", "System follows light mode");

    // Choose Sepia explicitly.
    click_settings(&mut rt, "settings-theme-sepia");
    assert!(!rt.state.look.follow_system);
    assert_eq!(rt.state.look.name, "sepia");

    // Choose Plain markdown.
    click_settings(&mut rt, "settings-md-plain");
    assert_eq!(rt.state.markdown, MarkdownMode::Plain);
    assert_eq!(*md_seen.lock().unwrap(), vec![MarkdownMode::Plain]);

    // Change `New sites in` (apply directly as folder dialog / fallback does).
    let custom_sites = dir.join("WorkSites");
    rt.update({
        let p = custom_sites.clone();
        move |s, tx| settings::apply_new_sites_in(s, p, tx)
    });
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.new_sites_in, custom_sites);
    assert_eq!(*folder_seen.lock().unwrap(), vec![custom_sites.clone()]);

    // Fresh start reads every setting back from app.json.
    let look_back = Look::load(Some(dir.clone()), None, None);
    assert_eq!(look_back.name, "sepia");
    let mut fresh = State::open(PathBuf::from("/p.md"), "# Heading\n\nBody".into());
    rubric_app::state::set_look(&mut fresh, look_back);
    rubric_app::state::load_saved_settings(&mut fresh, Some(&dir));
    assert_eq!(fresh.markdown_mode, MarkdownMode::Plain);
    assert!(fresh.spans.is_empty(), "Plain draws no heading sizes");
    assert_eq!(fresh.sites.default_parent, custom_sites);

    // Switching back to Styled draws heading size spans again.
    rubric_app::state::set_markdown_mode(&mut fresh, MarkdownMode::Styled);
    assert!(fresh.spans.iter().any(|sp| sp.size.is_some_and(|sz| sz > rubric_app::fonts::BODY)));

    // Esc in Settings closes the Settings window cleanly.
    rt.key(KeyEvent { key: Key::Escape, mods: Mods::default() });
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.shell_request, Some(rune::Shell::Close));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn settings_jev_key_file_mode_600_mask_show_change_remove_and_env_fallback() {
    use rubric_app::settings;
    let dir = config("s8-jev-key");

    // 1. With env key and no file: no control (the environment's key is the one in use).
    let mut rt = settings_runtime(&dir, true);
    assert!(rt.find("settings-jev-change").is_none());
    assert!(rt.find("settings-jev-show").is_none());
    assert!(rt.find("settings-jev-remove").is_none());
    assert!(!settings::jev_key_path(&dir).exists());
    rt.update(|s, _| s.env_key = false);
    rt.frame(1.0 / 60.0);

    // 2. Show on a typed key that is not saved yet writes nothing; Cancel leaves no file.
    click_settings(&mut rt, "settings-jev-change");
    type_settings(&mut rt, "jev_not_saved_1234");
    click_settings(&mut rt, "settings-jev-show");
    assert!(rt.state.key_editing && rt.state.key_revealed);
    assert!(!settings::jev_key_path(&dir).exists(), "Show never creates jev.key");
    click_settings(&mut rt, "settings-jev-cancel");
    assert!(!settings::jev_key_path(&dir).exists());

    // 3. With no key in the environment: click Change…, type a key, click Save key -> writes
    //    jev.key at mode 600, masked to 8 chars.
    rt.update(|s, _| s.env_key = false);
    click_settings(&mut rt, "settings-jev-change");
    assert!(rt.state.key_editing);
    let sample = "jev_test_01234567_a91f";
    type_settings(&mut rt, sample);
    click_settings(&mut rt, "settings-jev-save");
    assert!(!rt.state.key_editing);
    let key_path = settings::jev_key_path(&dir);
    assert!(key_path.is_file());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(&key_path).unwrap().permissions().mode() & 0o777, 0o600);
    }
    let masked = rt.elements().into_iter().find(|e| e.key.as_deref() == Some("settings-jev-value")).and_then(|e| e.text).unwrap();
    assert_eq!(masked, "jev_••••••••a91f");

    // 4. Show reveals the full key and Hide masks it again.
    click_settings(&mut rt, "settings-jev-show");
    let shown = rt.elements().into_iter().find(|e| e.key.as_deref() == Some("settings-jev-value")).and_then(|e| e.text).unwrap();
    assert_eq!(shown, sample);
    click_settings(&mut rt, "settings-jev-show");
    let re_masked = rt.elements().into_iter().find(|e| e.key.as_deref() == Some("settings-jev-value")).and_then(|e| e.text).unwrap();
    assert_eq!(re_masked, "jev_••••••••a91f");

    // 5. Remove… shows Keep then Remove in the icons' place; Keep leaves jev.key untouched.
    let rect_of = |rt: &Runtime<rubric_app::settings::SettingsState>, key: &str| {
        rt.elements().into_iter().find(|e| e.key.as_deref() == Some(key)).map(|e| e.rect).unwrap()
    };
    let folder_before = rect_of(&rt, "settings-folder-value");
    let change_h = rect_of(&rt, "settings-jev-change")[3];
    click_settings(&mut rt, "settings-jev-remove");
    assert!(rt.state.key_removing);
    assert_eq!(rect_of(&rt, "settings-folder-value"), folder_before, "the Remove step moves no row under it");
    assert_eq!(rect_of(&rt, "settings-jev-keep")[3], change_h, "Keep is as tall as the icons it replaces");
    assert_eq!(rect_of(&rt, "settings-jev-confirm-remove")[3], change_h);
    assert!(rt.find("settings-jev-change").is_none() && rt.find("settings-jev-show").is_none());
    let row = rect_of(&rt, "settings-jev-value");
    let keep = rect_of(&rt, "settings-jev-keep");
    assert!((keep[1] + keep[3] / 2.0 - (row[1] + row[3] / 2.0)).abs() < 1.0, "Keep sits on the key's row");
    assert!(rt.find("settings-jev-keep").is_some());
    assert!(rt.find("settings-jev-confirm-remove").is_some());
    let (kx, _) = rt.find("settings-jev-keep").unwrap();
    let (rx, _) = rt.find("settings-jev-confirm-remove").unwrap();
    assert!(kx < rx, "Keep sits before Remove key");
    click_settings(&mut rt, "settings-jev-keep");
    assert!(!rt.state.key_removing);
    assert!(key_path.is_file(), "Keep leaves jev.key on disk");

    // 6. A key in the environment is the one in use, whatever the file holds: no Remove….
    rt.update(|s, _| s.env_key = true);
    rt.frame(1.0 / 60.0);
    assert!(rt.find("settings-jev-remove").is_none());
    rt.update(|s, _| s.env_key = false);
    rt.frame(1.0 / 60.0);

    // 7. Remove… -> Remove key deletes jev.key; no key row is left.
    click_settings(&mut rt, "settings-jev-remove");
    click_settings(&mut rt, "settings-jev-confirm-remove");
    assert!(!rt.state.key_removing);
    assert!(!key_path.exists(), "Remove key deletes jev.key");
    assert!(rt.find("settings-jev-remove").is_none() && rt.find("settings-jev-show").is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_new_default_drafter_brings_its_tool_so_no_row_names_the_old_one() {
    let (mut rt, _sent) = s8_connected_rt("Hello.\n");
    rt.update(|s, _| {
        s.drafter = Some("opus, low".into());
        s.drafter_tool = Some("Claude Code".into());
        s.settings_set_drafter_req = Some(9001);
        rubric_app::state::incoming(s, Incoming::Response { id: 9001, result: Ok(json!({ "short": "openai/gpt-5, low", "tool": "OpenCode" })) });
    });
    assert_eq!(rt.state.drafter.as_deref(), Some("openai/gpt-5, low"));
    assert_eq!(rt.state.drafter_tool.as_deref(), Some("OpenCode"));
}

#[test]
fn settings_drafter_model_list_follows_tool_and_sends_set_drafter() {
    let dir = config("s8-drafter");
    let (mut rt, sent) = s8_connected_rt("# Post\n\nBody");
    rt.update({
        let cfg = dir.clone();
        move |s, _| {
            rubric_app::state::set_look(s, Look::load(Some(cfg), None, None));
        }
    });
    let opened = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    {
        let o = opened.clone();
        rt.update(move |s, _| {
            s.on_open_settings = Some(Box::new(move |_| { o.fetch_add(1, std::sync::atomic::Ordering::SeqCst); }));
        });
    }
    // Drain initial didOpen/cursor.
    while sent.try_recv().is_ok() {}

    // Ctrl+, opens Settings (NOT the quick themes panel) and queries harnesses + drafter.
    cmd(&mut rt, Key::Command(','));
    assert_eq!(opened.load(std::sync::atomic::Ordering::SeqCst), 1);
    assert!(rt.state.panels.is_empty(), "Ctrl+, opens Settings instead of quick themes panel");
    let msgs: Vec<Value> = std::iter::from_fn(|| sent.try_recv().ok()).collect();
    let h_id = msgs.iter().find(|m| m["method"] == "rubric/harnesses").expect("harnesses requested")["id"].as_i64().unwrap();
    let d_id = msgs.iter().find(|m| m["method"] == "rubric/drafter").expect("drafter requested")["id"].as_i64().unwrap();

    // Server answers harnesses and claude models.
    rt.update(move |s, _| {
        rubric_app::state::incoming(s, Incoming::Response {
            id: h_id,
            result: Ok(json!([
                { "name": "claude", "version": "2.1.0" },
                { "name": "opencode", "version": "1.2.0" }
            ])),
        });
        rubric_app::state::incoming(s, Incoming::Response {
            id: d_id,
            result: Ok(json!({
                "harness": "claude",
                "model": "opus",
                "effort": "low",
                "short": "opus, low",
                "models": ["opus", "sonnet"],
                "suggested": "opus",
                "efforts": ["low", "medium", "high"]
            })),
        });
    });
    assert_eq!(rt.state.settings_models, vec!["opus", "sonnet"]);
    // Opening asks every other installed tool's models too (left unanswered here).
    let early = sent.try_recv().expect("OpenCode's models asked as Settings opens");
    assert_eq!((early["method"].as_str(), early["params"]["harness"].as_str()), (Some("rubric/drafter"), Some("opencode")));
    // Its answer reaches the Settings window, so choosing OpenCode there shows them at once.
    let synced = std::rc::Rc::new(std::cell::RefCell::new(None::<rubric_app::settings::Snapshot>));
    let sy = synced.clone();
    rt.update(move |s, _| s.on_sync_settings = Some(Box::new(move |st| *sy.borrow_mut() = Some(rubric_app::state::settings_snapshot(st)))));
    let early_id = early["id"].as_i64().unwrap();
    rt.update(move |s, _| {
        rubric_app::state::incoming(s, Incoming::Response { id: early_id, result: Ok(json!({ "harness": "claude", "models": ["openai/gpt-6"], "efforts": ["low"] })) });
    });
    let snap = synced.borrow_mut().take().expect("Settings is told");
    assert_eq!(snap.models_by_tool.get("opencode").map(|k| k.models.as_slice()), Some(&["openai/gpt-6".to_string()][..]));
    assert_eq!(rt.state.settings_models, vec!["opus", "sonnet"], "Claude Code's list stays while it is chosen");
    rt.update(|s, _| s.on_sync_settings = None);

    // A model chosen in OpenCode, as Settings sends it: rubric/setDrafter with it, then its
    // models and steps asked; the kept list shows at once, never Claude's under OpenCode.
    rt.update(|s, _| {
        rubric_app::state::apply_settings_drafter(s, "opencode".into(), Some("openai/gpt-6".into()), Some("low".into()));
        rubric_app::state::query_settings_drafter(s, "opencode".into(), Some("openai/gpt-6".into()));
    });
    assert_eq!(rt.state.settings_models, vec!["openai/gpt-6"]);
    assert!(!rt.state.settings_models_loading);
    let set_msg = sent.try_recv().expect("rubric/setDrafter sent");
    assert_eq!(set_msg["method"], "rubric/setDrafter");
    assert_eq!((set_msg["params"]["harness"].as_str(), set_msg["params"]["model"].as_str(), set_msg["params"]["effort"].as_str()), (Some("opencode"), Some("openai/gpt-6"), Some("low")));
    let q = sent.try_recv().expect("drafter query for opencode");
    assert_eq!((q["method"].as_str(), q["params"]["harness"].as_str()), (Some("rubric/drafter"), Some("opencode")));
    let q_id = q["id"].as_i64().unwrap();
    rt.update(move |s, _| {
        rubric_app::state::incoming(s, Incoming::Response {
            id: q_id,
            result: Ok(json!({
                "harness": "opencode",
                "model": "openai/gpt-6",
                "effort": "low",
                "short": "gpt-6, low",
                "models": ["anthropic/claude-opus-4-5", "openai/gpt-6", "openai/gpt-5.1-codex"],
                "efforts": ["low", "medium", "high"]
            })),
        });
    });
    assert_eq!(rt.state.settings_models, vec!["anthropic/claude-opus-4-5", "openai/gpt-6", "openai/gpt-5.1-codex"]);
    assert_eq!(rt.state.settings_drafter.effort.as_deref(), Some("low"));

    // Saved drafter is persisted in app.json and restored on next start.
    let loaded = rubric_app::settings::load_app_settings(&dir);
    assert_eq!(loaded.drafter, Some(rubric_app::settings::SavedDrafter {
        harness: "opencode".into(),
        model: Some("openai/gpt-6".into()),
        effort: Some("low".into()),
    }));

    // Verify Settings UI renders OpenCode's models and sends pick callbacks.
    let mut srt = settings_runtime(&dir, false);
    open_drafting(&mut srt);
    let snap = rubric_app::state::settings_snapshot(&rt.state);
    srt.update(move |s, tx| { s.apply_snapshot(snap, tx); });
    srt.frame(1.0 / 60.0);
    let codex = rubric_app::chooser::model_key("settings", "opencode", "openai/gpt-5.1-codex");
    assert!(srt.find(&rubric_app::chooser::model_key("settings", "opencode", "anthropic/claude-opus-4-5")).is_some());
    assert!(srt.find(&codex).is_some());
    let chosen = std::sync::Arc::new(std::sync::Mutex::new(None));
    {
        let ch = chosen.clone();
        srt.update(move |s, _| {
            s.on_set_drafter = Some(Box::new(move |h, m, e| *ch.lock().unwrap() = Some((h, m, e))));
        });
    }
    click_settings(&mut srt, &codex);
    assert_eq!(*chosen.lock().unwrap(), Some(("opencode".into(), Some("openai/gpt-5.1-codex".into()), Some("low".into()))));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn settings_model_list_scrolls_to_the_chosen_model() {
    let dir = config("s8-model-reveal");
    let (rt, _sent) = s8_connected_rt("Hello.\n");
    let mut snap = rubric_app::state::settings_snapshot(&rt.state);
    snap.has_server = true;
    snap.harness = "opencode".into();
    snap.models = (0..20).map(|i| format!("openai/model-{i}")).collect();
    snap.model = Some("openai/model-15".into());
    let mut srt = settings_runtime(&dir, false);
    open_drafting(&mut srt);
    srt.update(move |s, tx| { s.apply_snapshot(snap, tx); });
    srt.frame(1.0 / 60.0);
    srt.frame(1.0 / 60.0);
    let rect = |key: &str| srt.elements().into_iter().find(|e| e.key.as_deref() == Some(key)).unwrap_or_else(|| panic!("no {key}")).rect;
    let (list, row) = (rect("settings-models-scroll"), rect(&rubric_app::chooser::model_key("settings", "opencode", "openai/model-15")));
    assert!(row[1] >= list[1] && row[1] + row[3] <= list[1] + list[3], "chosen row {row:?} outside the list {list:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn site_settings_open_as_a_window_and_save_writes_the_name_the_address_and_the_folder() {
    let dir = config("s10-site-form");
    let site = dir.join("low-tide");
    std::fs::create_dir_all(site.join("pages/posts")).unwrap();
    std::fs::write(site.join("rubric.md"), "::: theme paper\n").unwrap();
    std::fs::write(
        site.join("hugo.toml"),
        "# keep comment\nbaseURL = \"https://lowtide.blog/\"\ntitle = \"Low Tide\"\nlanguageCode = \"en-us\"\n\n[params]\n  note = \"stay\"\n",
    ).unwrap();
    std::fs::write(site.join("pages/_index.md"), "---\n# home comment\ntitle: \"Low Tide\"\n---\n\nHome.\n").unwrap();
    let post_path = site.join("pages/posts/coast.md");
    let post_text = "---\ntitle: \"Three days on the coast path\"\ndate: 2026-06-12\n---\n\nBody text.\n";
    std::fs::write(&post_path, post_text).unwrap();

    let (client, _sent) = rubric_app::lsp::Client::recording();
    let mut s = State::open(post_path.clone(), post_text.into());
    s.sites.config_dir = Some(dir.clone());
    s.width = 1400.0;
    s.height = 900.0;
    rubric_app::state::connected(&mut s, client);
    let mut rt = Runtime::with_text(s, rubric_app::view, (1400.0, 900.0), Env::new(false, 1.0), rubric_app::fonts::text_system());
    rt.on_key = Some(rubric_app::editor::window_key);
    rt.frame(0.0);
    rt.frame(1.0 / 60.0);
    let opened = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let o = opened.clone();
    rt.update(move |s, _| {
        s.site_settings.on_open = Some(Box::new(move |s: &State| o.borrow_mut().push(rubric_app::settings::site_snapshot(s, true))));
    });

    cmd(&mut rt, Key::Command('o'));
    let home = site.join("pages/_index.md");
    rt.update(move |s, _| {
        s.site_pages = rubric_app::state::SitePages::parse(&pages_reply(&home, &post_path, &post_path));
    });
    settle(&mut rt);

    // The drawer's sliders open the window with what is on disk; nothing is drawn in the drawer.
    press_named(&mut rt, "Site settings");
    assert!(rt.state.site_settings.open);
    {
        let snaps = opened.borrow();
        let snap = snaps.last().expect("the window is opened");
        assert!(snap.fresh);
        assert_eq!((snap.name.as_str(), snap.address.as_str()), ("Low Tide", "lowtide.blog"));
        assert!(snap.folder.as_ref().is_some_and(|f| f.ends_with("low-tide/public")), "no folder kept: the site's public/");
    }
    let toml_before = std::fs::read_to_string(site.join("hugo.toml")).unwrap();

    // Save writes the name, the address and the folder, and closes it.
    let out = dir.join("published");
    rt.update({
        let out = out.clone();
        move |s, tx| rubric_app::settings::site_asked(s, rubric_app::site_window::Ask::Save { name: "North Coast".into(), address: "northcoast.blog".into(), folder: Some(out) }, tx)
    });
    rt.frame(1.0 / 60.0);
    let toml = std::fs::read_to_string(site.join("hugo.toml")).unwrap();
    assert_ne!(toml, toml_before);
    assert!(toml.contains("title = \"North Coast\"") && toml.contains("baseURL = \"https://northcoast.blog/\""));
    assert!(toml.starts_with("# keep comment\n") && toml.contains("note = \"stay\""), "the rest is kept");
    assert!(std::fs::read_to_string(site.join("pages/_index.md")).unwrap().contains("title: \"North Coast\""));
    assert_eq!(rubric_app::publish::folder(&rt.state), Some(out));
    assert!(!rt.state.site_settings.open, "Save closes it");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The Site settings window alone, showing `snap` as when it opens, with what it asks collected
/// and whether it closed.
fn site_window(snap: rubric_app::site_window::Snapshot) -> (Runtime<rubric_app::site_window::SiteWindow>, std::sync::mpsc::Receiver<rubric_app::site_window::Ask>, std::sync::Arc<std::sync::atomic::AtomicBool>) {
    let (to, asked) = std::sync::mpsc::channel();
    let hidden = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let h = hidden.clone();
    let mut w = rubric_app::site_window::SiteWindow::default();
    w.to_main = Some(Box::new(move |a| { let _ = to.send(a); }));
    w.on_hidden = Some(Box::new(move || h.store(true, std::sync::atomic::Ordering::SeqCst)));
    let size = (rubric_app::site_window::WINDOW_WIDTH, rubric_app::site_window::WINDOW_HEIGHT);
    let mut rt = Runtime::with_text(w, rubric_app::site_window::view, size, Env::new(false, 1.0), rubric_app::fonts::text_system());
    rt.on_key = Some(rubric_app::site_window::key);
    rt.frame(0.0);
    rt.update(move |w, tx| w.apply(rubric_app::site_window::Snapshot { fresh: true, ..snap }, tx));
    rt.frame(1.0 / 60.0);
    (rt, asked, hidden)
}

#[test]
fn site_settings_cancel_and_esc_ask_nothing_and_save_asks_with_what_was_typed() {
    use rubric_app::site_window::{Ask, Snapshot};
    let snap = Snapshot { name: "Low Tide".into(), address: "lowtide.blog".into(), folder: Some("/x/low-tide/public".into()), ..Snapshot::default() };
    let (mut rt, asked, hidden) = site_window(snap.clone());
    assert!(rt.elements().iter().any(|e| e.key.as_deref() == Some("site-name") && e.focused), "Name has the keys");
    for ch in " North".chars() {
        rt.ime(Ime::Commit(ch.to_string()));
        rt.frame(1.0 / 60.0);
    }
    press_in(&mut rt, "site-cancel");
    assert!(asked.try_recv().is_err(), "Cancel asks nothing");
    assert!(hidden.load(std::sync::atomic::Ordering::SeqCst), "and closes");

    let (mut rt, asked, hidden) = site_window(snap.clone());
    rt.key(KeyEvent { key: Key::Escape, mods: Mods::default() });
    rt.frame(1.0 / 60.0);
    assert!(asked.try_recv().is_err() && hidden.load(std::sync::atomic::Ordering::SeqCst), "Esc asks nothing and closes");

    // A folder typed when no chooser answers is saved with the rest; one not absolute is refused.
    let (mut rt, asked, _) = site_window(snap);
    rt.ime(Ime::Commit(" Bay".into()));
    rt.frame(1.0 / 60.0);
    rt.update(|w, tx| {
        w.type_folder(tx);
        w.folder_edit = rune::TextEdit::new("site-out");
    });
    rt.frame(1.0 / 60.0);
    press_in(&mut rt, "site-save");
    assert!(asked.try_recv().is_err(), "a folder not absolute is not saved");
    assert!(rt.find("site-folder-error").is_some());
    rt.update(|w, _| w.folder_edit = rune::TextEdit::new("/x/elsewhere"));
    rt.frame(1.0 / 60.0);
    press_in(&mut rt, "site-save");
    assert_eq!(asked.try_recv().ok(), Some(Ask::Save { name: "Low Tide Bay".into(), address: "lowtide.blog".into(), folder: Some("/x/elsewhere".into()) }));
}

#[test]
fn jev_error_diagnostic_surfaces_no_jev_key_and_server_errors_in_status_line() {
    let (mut rt, _sent) = s8_connected_rt("::: a quote\n:::");
    let uri = rt.state.uri.clone();

    // Missing key diagnostic -> "No Jev key" with Settings action.
    rt.update({
        let uri = uri.clone();
        move |s, _| {
            rubric_app::state::incoming(s, Incoming::Notification {
                method: "textDocument/publishDiagnostics".into(),
                params: json!({
                    "uri": uri,
                    "diagnostics": [{
                        "range": { "start": { "line": 0, "character": 0 }, "end": { "line": 0, "character": 11 } },
                        "severity": 2,
                        "code": "jev-error",
                        "source": "rubric",
                        "message": "could not reach Jev: TYPESAFE_API_KEY is not set"
                    }]
                }),
            });
        }
    });
    rt.frame(1.0 / 60.0);
    let no_key = rubric_app::draft::line(&rt.state).expect("status shown");
    assert_eq!(no_key.actions.len(), 1);
    // Its one action opens Settings.
    let opened = std::rc::Rc::new(std::cell::Cell::new(0));
    let o = opened.clone();
    rt.update(move |s, _| s.on_open_settings = Some(Box::new(move |_| o.set(o.get() + 1))));
    rt.update(|s, tx| rubric_app::draft::status_pressed(s, 0, tx));
    assert_eq!(opened.get(), 1);

    // Refused key diagnostic -> distinct refused status with Settings action.
    let uri2 = uri.clone();
    rt.update(move |s, _| {
        rubric_app::state::incoming(s, Incoming::Notification {
            method: "textDocument/publishDiagnostics".into(),
            params: json!({
                "uri": uri2,
                "diagnostics": [{
                    "range": { "start": { "line": 0, "character": 0 }, "end": { "line": 0, "character": 11 } },
                    "severity": 2,
                    "code": "jev-error",
                    "source": "rubric",
                    "message": "Jev refused the key",
                    "data": { "kind": "refused" }
                }]
            }),
        });
    });
    rt.frame(1.0 / 60.0);
    let refused = rubric_app::draft::line(&rt.state).expect("status shown");
    assert_ne!(refused.label, no_key.label, "a refused key is not a missing one");
    assert_eq!(refused.actions.len(), 1, "refused key offers Settings");
    rt.update(|s, tx| rubric_app::draft::status_pressed(s, 0, tx));
    assert_eq!(opened.get(), 2, "Settings opens on refused key action");

    // Unreachable Jev diagnostic -> no action, server error detail passed on.
    rt.update(move |s, _| {
        s.jev_refused = false;
        rubric_app::state::incoming(s, Incoming::Notification {
            method: "textDocument/publishDiagnostics".into(),
            params: json!({
                "uri": uri,
                "diagnostics": [{
                    "range": { "start": { "line": 0, "character": 0 }, "end": { "line": 0, "character": 11 } },
                    "severity": 2,
                    "code": "jev-error",
                    "source": "rubric",
                    "message": "could not reach Jev: HTTP 503 Service Unavailable",
                    "data": { "kind": "unreachable" }
                }]
            }),
        });
    });
    rt.frame(1.0 / 60.0);
    let said = rubric_app::draft::line(&rt.state).expect("status shown");
    assert_ne!(said.label, no_key.label);
    assert_ne!(said.label, refused.label);
    assert!(said.actions.is_empty());
    assert!(said.fact.contains("503"), "the server's error is passed on: {}", said.fact);
}

/// Opens `path` in a fresh runtime of the same site, with a recording client.
fn reopen(path: &PathBuf) -> Runtime<State> {
    let (client, _sent) = rubric_app::lsp::Client::recording();
    let mut s = State::open(path.clone(), std::fs::read_to_string(path).unwrap());
    s.width = 1000.0;
    s.height = 700.0;
    rubric_app::state::connected(&mut s, client);
    let mut rt = Runtime::with_text(s, rubric_app::view, (1000.0, 700.0), Env::new(false, 1.0), rubric_app::fonts::text_system());
    rt.poll = Some(rubric_app::state::poll);
    rt.on_key = Some(rubric_app::editor::window_key);
    rt.frame(0.0);
    rt
}

#[test]
fn a_second_rescue_of_one_post_gets_its_own_name_and_the_newest_is_offered() {
    let (mut rt, _sent, dir, _home, first, _second) = site_runtime("s9-rescue-twice");
    rt.ime(Ime::Commit("First rescue.\n".into()));
    rt.frame(1.0 / 60.0);
    let first_text = rubric_app::state::full_text(&rt.state);
    std::fs::write(&first, "---\ntitle: Disk one\n---\n\nElsewhere.\n").unwrap();
    rubric_app::state::shut(&mut rt.state);
    let kept1 = dir.join(".rubric/unsaved/posts/first.md");
    assert_eq!(std::fs::read_to_string(&kept1).unwrap(), first_text);

    let mut rt2 = reopen(&first);
    rt2.ime(Ime::Commit("Second rescue.\n".into()));
    rt2.frame(1.0 / 60.0);
    let second_text = rubric_app::state::full_text(&rt2.state);
    std::fs::write(&first, "---\ntitle: Disk two\n---\n\nElsewhere again.\n").unwrap();
    rubric_app::state::shut(&mut rt2.state);
    let kept2 = dir.join(".rubric/unsaved/posts/first.md.rescues/2.md");
    assert_eq!(std::fs::read_to_string(&kept1).unwrap(), first_text, "the earlier rescue is never written over");
    assert_eq!(std::fs::read_to_string(&kept2).unwrap(), second_text);

    let rt3 = reopen(&first);
    assert_eq!(rt3.state.unsaved_kept.as_deref(), Some(kept2.as_path()), "the newest rescue is offered");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Opens the drawer with the three posts of `site_runtime` listed.
fn drawer_with_pages(rt: &mut Runtime<State>, home: &PathBuf, first: &PathBuf, second: &PathBuf) {
    cmd_key(rt, 'o', false);
    rt.frame(1.0 / 60.0);
    let pages_id = rt.state.pages_req.unwrap();
    rubric_app::state::incoming(&mut rt.state, rubric_app::lsp::Incoming::Response { id: pages_id, result: Ok(pages_reply(home, first, second)) });
    rt.frame(1.0 / 60.0);
}

#[test]
fn deleting_the_open_post_saves_its_writing_first_and_trashes_its_rescue() {
    let (mut rt, _sent, dir, home, first, second) = site_runtime("s9-delete-typed");
    let kept = dir.join(".rubric/unsaved/posts/first.md");
    std::fs::create_dir_all(kept.parent().unwrap()).unwrap();
    std::fs::write(&kept, "rescued earlier\n").unwrap();
    rt.ime(Ime::Commit("Typed just now.\n".into()));
    rt.frame(1.0 / 60.0);
    let typed = rubric_app::state::full_text(&rt.state);
    drawer_with_pages(&mut rt, &home, &first, &second);
    rt.update(|s, tx| assert!(rubric_app::posts::delete_post(s, first.clone(), tx)));

    assert!(!first.exists());
    assert_eq!(std::fs::read_to_string(dir.join(".rubric/trash/first.md")).unwrap(), typed, "the trash holds what was typed");
    assert!(!kept.exists(), "the rescue leaves .rubric/unsaved/");
    assert_eq!(std::fs::read_to_string(dir.join(".rubric/trash/first-unsaved.md")).unwrap(), "rescued earlier\n");
    assert_eq!(rt.state.path, second);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn deleting_the_open_post_while_it_changed_on_disk_deletes_nothing() {
    let (mut rt, _sent, dir, home, first, second) = site_runtime("s9-delete-conflict");
    rt.ime(Ime::Commit("Typed just now.\n".into()));
    rt.frame(1.0 / 60.0);
    let typed = rubric_app::state::full_text(&rt.state);
    let external = "---\ntitle: Elsewhere\n---\n\nFrom another program.\n";
    std::fs::write(&first, external).unwrap();
    drawer_with_pages(&mut rt, &home, &first, &second);
    rt.update(|s, tx| assert!(!rubric_app::posts::delete_post(s, first.clone(), tx)));

    assert_eq!(std::fs::read_to_string(&first).unwrap(), external, "the post stays where it was");
    assert!(!dir.join(".rubric/trash").exists(), "nothing went to the trash");
    assert_eq!(rt.state.path, first);
    assert_eq!(rubric_app::state::full_text(&rt.state), typed, "the writing is kept");
    assert!(rt.state.flash.is_some(), "a warning shows");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn until_a_site_opens_its_first_page_the_writing_takes_no_keys_and_retry_starts_the_server_again() {
    let dir = std::env::temp_dir().join(format!("rubric-app-s9-waiting-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("pages/posts")).unwrap();
    std::fs::write(dir.join("rubric.md"), "").unwrap();
    let mut s = State::open_folder(dir.clone());
    s.width = 1000.0;
    s.height = 700.0;
    let starts = std::rc::Rc::new(std::cell::RefCell::new(Vec::<(Option<PathBuf>, PathBuf, u64)>::new()));
    let rec = starts.clone();
    s.on_switch_site = Some(Box::new(move |old, new, generation| rec.borrow_mut().push((old, new, generation))));
    let mut rt = Runtime::with_text(s, rubric_app::view, (1000.0, 700.0), Env::new(false, 1.0), rubric_app::fonts::text_system());
    rt.on_key = Some(rubric_app::editor::window_key);
    rt.frame(0.0);

    assert!(!editor_focused(&rt));
    rt.ime(Ime::Commit("lost words".into()));
    rt.frame(1.0 / 60.0);
    let (x, y) = rt.find("writing-body").expect("the writing's column is drawn");
    rt.pointer_down(x, y + 200.0);
    rt.pointer_up(x, y + 200.0);
    rt.frame(1.0 / 60.0);
    rt.ime(Ime::Commit("more lost words".into()));
    rt.frame(1.0 / 60.0);
    assert!(!editor_focused(&rt), "no click focuses the writing");
    assert_eq!(rt.state.edit.text, "", "nothing typed lands while no page is open");
    assert!(rt.find("post-title").is_none() || !rt.elements().into_iter().any(|e| e.key.as_deref() == Some("post-title") && e.focused));

    // The server did not start: Retry starts it again for the same site.
    rt.update(|s, _| assert!(rubric_app::state::site_not_started(s, 0)));
    rt.frame(1.0 / 60.0);
    let (ax, ay) = rt.find("status-action").expect("Retry");
    rt.pointer_down(ax, ay);
    rt.pointer_up(ax, ay);
    rt.frame(1.0 / 60.0);
    assert!(!rt.state.site_failed);
    let got = starts.borrow().clone();
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].0, None);
    assert_eq!(got[0].1, dir);
    assert_eq!(got[0].2, rt.state.site_gen);
    // A late failure of the earlier start is not shown.
    assert!(!rubric_app::state::site_not_started(&mut rt.state, 0));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A site whose home page is open, with `hugo.toml` holding `toml`.
fn home_open_runtime(name: &str, toml: &str) -> (Runtime<State>, PathBuf, PathBuf) {
    let site = std::env::temp_dir().join(format!("rubric-app-s9-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&site);
    std::fs::create_dir_all(site.join("pages/posts")).unwrap();
    std::fs::write(site.join("rubric.md"), "").unwrap();
    std::fs::write(site.join("hugo.toml"), toml).unwrap();
    let home = site.join("pages/_index.md");
    std::fs::write(&home, "---\ntitle: \"Low Tide\"\n---\n\nHome.\n").unwrap();
    let (client, _sent) = rubric_app::lsp::Client::recording();
    let mut s = State::open(home.clone(), std::fs::read_to_string(&home).unwrap());
    s.width = 1000.0;
    s.height = 700.0;
    s.sites.config_dir = Some(site.join("config"));
    rubric_app::state::connected(&mut s, client);
    let mut rt = Runtime::with_text(s, rubric_app::view, (1000.0, 700.0), Env::new(false, 1.0), rubric_app::fonts::text_system());
    rt.poll = Some(rubric_app::state::poll);
    rt.on_key = Some(rubric_app::editor::window_key);
    rt.frame(0.0);
    (rt, site, home)
}

#[test]
fn site_settings_with_the_home_page_open_saves_its_typed_writing_with_the_new_name() {
    let (mut rt, site, home) = home_open_runtime("settings-home", "baseURL = \"/\"\ntitle = \"Low Tide\" # shown in tabs\n");
    rt.ime(Ime::Commit("Typed on the home page.\n".into()));
    rt.frame(1.0 / 60.0);
    rt.update(|s, tx| {
        rubric_app::settings::open_site_settings(s, tx);
        rubric_app::settings::site_asked(s, rubric_app::site_window::Ask::Save { name: "North Coast".into(), address: "northcoast.blog".into(), folder: None }, tx);
    });
    rt.frame(1.0 / 60.0);

    let idx = std::fs::read_to_string(&home).unwrap();
    assert!(idx.contains("Typed on the home page."), "the typed writing is kept: {idx:?}");
    assert!(idx.contains("title: \"North Coast\""), "the new name is the home page's title: {idx:?}");
    assert!(rubric_app::state::clean(&rt.state), "the open page holds what is on disk");
    assert_eq!(rt.state.title_edit.text, "North Coast");
    assert_eq!(
        std::fs::read_to_string(site.join("hugo.toml")).unwrap(),
        "baseURL = \"https://northcoast.blog/\"\ntitle = \"North Coast\" # shown in tabs\n",
        "both lines in one write, the trailing comment kept"
    );
    assert!(rt.state.site_settings.error.is_none());
    std::fs::remove_dir_all(&site).unwrap();
}

#[test]
fn site_settings_write_nothing_when_hugo_toml_cannot_be_edited_safely() {
    for (label, toml) in [
        ("quoted", "baseURL = \"/\"\n\"title\" = \"Low Tide\"\n"),
        ("multiline", "baseURL = \"/\"\ntitle = \"\"\"Low\nTide\"\"\"\n"),
    ] {
        let (mut rt, site, home) = home_open_runtime(&format!("settings-refuse-{label}"), toml);
        let home_before = std::fs::read_to_string(&home).unwrap();
        let save = |name: String, address: String| rubric_app::site_window::Ask::Save { name, address, folder: None };
        rt.update(move |s, tx| {
            rubric_app::settings::open_site_settings(s, tx);
            rubric_app::settings::site_asked(s, save("North Coast".into(), "northcoast.blog".into()), tx);
        });
        rt.frame(1.0 / 60.0);
        assert_eq!(std::fs::read_to_string(site.join("hugo.toml")).unwrap(), toml, "{label}: hugo.toml untouched");
        assert_eq!(std::fs::read_to_string(&home).unwrap(), home_before, "{label}: home page untouched");
        assert!(rt.state.site_settings.error.is_some(), "{label}: the window says it was not saved");
        assert!(rt.state.site_settings.open, "{label}: a refused save keeps the window open");
        // Saved as it is on disk, it closes.
        rt.update(move |s, tx| {
            let (n, a) = (s.site_settings.last_name.clone(), s.site_settings.last_address.clone());
            rubric_app::settings::site_asked(s, save(n, a), tx);
        });
        assert!(!rt.state.site_settings.open, "{label}: nothing left to save, the window closes");
        std::fs::remove_dir_all(&site).unwrap();
    }

    // A hugo.toml that cannot be read (a folder in its place) is never written over.
    let (mut rt, site, home) = home_open_runtime("settings-unreadable", "");
    std::fs::remove_file(site.join("hugo.toml")).unwrap();
    std::fs::create_dir(site.join("hugo.toml")).unwrap();
    let home_before = std::fs::read_to_string(&home).unwrap();
    rt.update(|s, tx| {
        rubric_app::settings::open_site_settings(s, tx);
        let address = s.site_settings.last_address.clone();
        rubric_app::settings::site_asked(s, rubric_app::site_window::Ask::Save { name: "North Coast".into(), address, folder: None }, tx);
    });
    assert!(site.join("hugo.toml").is_dir());
    assert_eq!(std::fs::read_to_string(&home).unwrap(), home_before);
    assert!(rt.state.site_settings.error.is_some());
    std::fs::remove_dir_all(&site).unwrap();
}

/// The open site A and site B, listed; the app on A's post at `width`.
fn two_sites_runtime(name: &str, width: f32) -> (Runtime<State>, PathBuf, PathBuf, PathBuf, PathBuf) {
    let root = std::env::temp_dir().join(format!("rubric-app-s9-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let cfg = root.join("config");
    std::fs::create_dir_all(&cfg).unwrap();
    let site_a = make_temp_site(&root, "low-tide", "Low Tide", "paper", "Coast walk");
    let site_b = make_temp_site(&root, "kiln", "Kiln & Clay", "terminal", "Ash glaze");
    let mut list = Vec::new();
    rubric_app::sites::upsert_site(&mut list, site_a.clone(), "Low Tide".into(), 200);
    rubric_app::sites::upsert_site(&mut list, site_b.clone(), "Kiln & Clay".into(), 100);
    rubric_app::sites::save_list(Some(&cfg), &list).unwrap();
    let post_a = site_a.join("pages/posts/first.md");
    let (client, _sent) = rubric_app::lsp::Client::recording();
    let mut s = State::open(post_a.clone(), std::fs::read_to_string(&post_a).unwrap());
    s.width = width;
    s.height = 800.0;
    s.sites.config_dir = Some(cfg.clone());
    s.sites.default_parent = root.clone();
    rubric_app::state::connected(&mut s, client);
    s.on_switch_site = Some(Box::new(|_, _, _| {}));
    let mut rt = Runtime::with_text(s, rubric_app::view, (width, 800.0), Env::new(false, 1.0), rubric_app::fonts::text_system());
    rt.on_key = Some(rubric_app::editor::window_key);
    rt.frame(0.0);
    (rt, root, cfg, site_a, site_b)
}

#[test]
fn remove_from_list_on_the_open_site_stays_removed_when_sites_opens_again() {
    let (mut rt, root, cfg, site_a, _site_b) = two_sites_runtime("remove-open", 1200.0);
    rt.update(|s, tx| rubric_app::sites::open(s, tx));
    rt.frame(1.0 / 60.0);
    let idx = rt.state.sites.tiles.iter().position(|t| t.path == std::fs::canonicalize(&site_a).unwrap() || t.path == site_a).expect("A's tile");
    rt.update(move |s, tx| rubric_app::sites::open_tile_menu(s, idx, tx));
    rt.frame(1.0 / 60.0);
    press(&mut rt, Key::Down); // Remove from list (Show folder is first)
    press(&mut rt, Key::Enter);
    assert_eq!(rubric_app::sites::load_list(Some(&cfg)).len(), 1);
    rt.update(|s, tx| rubric_app::sites::close(s, tx));
    rt.update(|s, tx| rubric_app::sites::open(s, tx));
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.sites.tiles.len(), 1, "the open site is not put back");
    assert_eq!(rubric_app::sites::load_list(Some(&cfg)).len(), 1);
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn up_and_down_on_the_sites_grid_move_by_its_columns() {
    // 800 points wide: three tiles a row (New site, A, B on the first; a fourth below).
    let (mut rt, root, cfg, _a, _b) = two_sites_runtime("grid-keys", 800.0);
    let c = make_temp_site(&root, "dunes", "Dunes", "paper", "Sand");
    let d = make_temp_site(&root, "reef", "Reef", "paper", "Coral");
    let mut list = rubric_app::sites::load_list(Some(&cfg));
    rubric_app::sites::upsert_site(&mut list, c, "Dunes".into(), 50);
    rubric_app::sites::upsert_site(&mut list, d, "Reef".into(), 40);
    rubric_app::sites::save_list(Some(&cfg), &list).unwrap();
    rt.update(|s, tx| rubric_app::sites::open(s, tx));
    rt.frame(1.0 / 60.0);
    rt.update(|s, _| s.sites.selected = 0);
    press(&mut rt, Key::Down);
    assert_eq!(rt.state.sites.selected, 3, "down one row of three");
    press(&mut rt, Key::Down);
    assert_eq!(rt.state.sites.selected, 3, "no row below");
    press(&mut rt, Key::Up);
    assert_eq!(rt.state.sites.selected, 0);
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn a_new_site_folder_typed_without_a_leading_slash_or_tilde_is_refused() {
    let (mut rt, root, _cfg, _a, _b) = two_sites_runtime("relative-folder", 1200.0);
    let relative = format!("rubric-s9-relative-{}", std::process::id());
    rt.update(|s, tx| rubric_app::sites::open(s, tx));
    rt.update(|s, tx| rubric_app::sites::open_new_site_sheet(s, tx));
    let typed = relative.clone();
    rt.update(move |s, tx| {
        if let Some(rubric_app::sites::Sheet::NewSite { name, editing_path, path_edit, .. }) = &mut s.sites.sheet {
            *name = rune::TextEdit::new("Somewhere");
            *editing_path = true;
            *path_edit = rune::TextEdit::new(typed);
        }
        rubric_app::sites::submit_new_site(s, tx);
    });
    // `rubric new` runs in the repo, the app in app/: neither gets the folder.
    let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_path_buf();
    let mut leaked = false;
    for made in [std::env::current_dir().unwrap().join(&relative), repo.join(&relative)] {
        leaked |= made.exists();
        let _ = std::fs::remove_dir_all(&made);
    }
    assert!(!leaked, "no site made beside wherever the app started");
    assert!(matches!(&rt.state.sites.sheet, Some(rubric_app::sites::Sheet::NewSite { error: Some(_), .. })), "refused in the sheet");
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn cancel_closes_each_sites_sheet_and_makes_or_opens_nothing() {
    let (mut rt, root, cfg, site_a, _b) = two_sites_runtime("sheet-cancel", 1200.0);
    let opened = rt.state.current_site.clone();
    let folders = || std::fs::read_dir(&root).unwrap().count();
    let before = folders();
    rt.update(|s, tx| rubric_app::sites::open(s, tx));
    // New site, with a name typed: Cancel makes no folder and opens nothing.
    rt.update(|s, tx| rubric_app::sites::open_new_site_sheet(s, tx));
    rt.ime(Ime::Commit("Harbor".into()));
    rt.frame(1.0 / 60.0);
    click(&mut rt, "sites-sheet-cancel");
    assert!(rt.state.sites.sheet.is_none(), "the sheet closes");
    assert!(rt.state.sites.open, "Sites stays open");
    assert_eq!(folders(), before, "no folder made");
    assert_eq!(rubric_app::sites::load_list(Some(&cfg)).len(), 2, "no site listed");
    // Already a site (Open Low Tide): Cancel opens nothing.
    rt.update(|s, tx| rubric_app::sites::open_new_site_sheet(s, tx));
    rt.ime(Ime::Commit("Low Tide".into()));
    rt.frame(1.0 / 60.0);
    assert!(matches!(&rt.state.sites.sheet, Some(rubric_app::sites::Sheet::NewSite { name, .. }) if name.text == "Low Tide"), "the name is typed");
    click(&mut rt, "sites-sheet-cancel");
    assert!(rt.state.sites.sheet.is_none() && rt.state.sites.open);
    assert_eq!(rt.state.current_site, opened, "the site there is not opened");
    // Not a site (Make a site here): Cancel makes nothing there.
    let bare = root.join("bare");
    std::fs::create_dir_all(&bare).unwrap();
    let picked = bare.clone();
    rt.update(move |s, tx| rubric_app::sites::handle_folder_picked(s, rubric_app::sites::FolderPurpose::OpenFolder, picked, tx));
    click(&mut rt, "sites-sheet-cancel");
    assert!(rt.state.sites.sheet.is_none() && rt.state.sites.open);
    assert!(!bare.join("rubric.md").exists(), "no site made in the folder");
    // A folder typed by hand (Open): Cancel opens nothing.
    let typed = site_a.display().to_string();
    rt.update(|s, tx| rubric_app::sites::open_manual_folder(s, rubric_app::sites::FolderPurpose::OpenFolder, tx));
    rt.ime(Ime::Commit(typed));
    rt.frame(1.0 / 60.0);
    click(&mut rt, "sites-sheet-cancel");
    assert!(rt.state.sites.sheet.is_none() && rt.state.sites.open);
    assert_eq!(rt.state.current_site, opened);
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn a_width_or_pane_chosen_in_view_leaves_it_open_with_the_choice_shown() {
    use rubric_app::toolbar::{PageWidth, view_open};
    let mut rt = runtime("# Walk\n\nBody.", 0);
    rt.frame(1.0 / 60.0);
    let on = |rt: &Runtime<State>, row: &str| {
        rt.state.panels.first().and_then(|p| p.rows.iter().find_map(|r| match r {
            rubric_app::panel::Row::Icons { id, choices, on, .. } if id == row => Some(choices[*on].id.clone()),
            _ => None,
        }))
    };
    click(&mut rt, "toolbar-view");
    // By pointer: a width, then a pane.
    click(&mut rt, "row-view-phone");
    assert!(view_open(&rt.state), "Phone width leaves View open");
    assert_eq!(rt.state.page_width, PageWidth::Phone);
    assert_eq!(on(&rt, "width").as_deref(), Some("phone"));
    click(&mut rt, "row-view-page");
    settle_slide(&mut rt);
    assert!(view_open(&rt.state), "Page only leaves View open");
    assert_eq!(rt.state.split, 0.0);
    assert_eq!(on(&rt, "panes").as_deref(), Some("page"));
    click(&mut rt, "row-view-desktop");
    assert!(view_open(&rt.state));
    assert_eq!((rt.state.page_width, on(&rt, "width").as_deref()), (PageWidth::Desktop, Some("desktop")));
    // By key while it is open.
    cmd_key(&mut rt, 'm', true);
    assert!(view_open(&rt.state), "its key leaves View open");
    assert_eq!((rt.state.page_width, on(&rt, "width").as_deref()), (PageWidth::Phone, Some("phone")));
    cmd_key(&mut rt, '1', false);
    settle_slide(&mut rt);
    assert!(view_open(&rt.state));
    assert_eq!((rt.state.split, on(&rt, "panes").as_deref()), (0.5, Some("both")));
    // Esc closes it.
    press(&mut rt, Key::Escape);
    assert!(!view_open(&rt.state));
}

#[test]
fn a_click_in_the_writings_margin_places_the_caret_on_that_line_and_below_the_last_line_at_the_end() {
    let body: String = (0..12).map(|i| format!("Line {i} of the walk along the coast.\n")).collect();
    let text = format!("---\ntitle: Coast\n---\n\n{body}");
    let mut rt = runtime(&text, 0);
    rt.frame(1.0 / 60.0);
    let line_five = rt.state.edit.text.find("Line 5").unwrap();
    let line = rt.text_line("editor", line_five).expect("line 5 is laid out");
    let body_rect = rect_of(&rt, "writing-body");
    let editor = rect_of(&rt, "editor");
    // Left of the text, in the margin, halfway down line 5.
    let (mx, my) = ((body_rect[0] + editor[0]) * 0.5, line.rect[1] + line.rect[3] * 0.5);
    assert!(mx < editor[0], "the press is in the margin");
    rt.pointer_down(mx, my);
    rt.pointer_up(mx, my);
    rt.frame(1.0 / 60.0);
    let (a, _) = rt.state.edit.range();
    assert_eq!(a, line_five, "the caret goes to the start of the line clicked beside");
    assert!(editor_focused(&rt));

    // Below the last line: the end.
    let last = rt.text_line("editor", rt.state.edit.text.len()).unwrap();
    let below = last.rect[1] + last.rect[3] + 12.0;
    assert!(below < body_rect[1] + body_rect[3], "the column reaches below the last line");
    rt.pointer_down(editor[0] + 10.0, below);
    rt.pointer_up(editor[0] + 10.0, below);
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.edit.range().0, rt.state.edit.text.len());
}

#[test]
fn the_key_row_follows_where_the_servers_key_comes_from_and_the_typed_key_is_hidden_until_show() {
    let cfg = config("s9-key-source");
    rubric_app::settings::write_jev_key_file(&cfg, "jev_file_key_7777").unwrap();
    let mut rt = settings_runtime(&cfg, false);
    // The server's key is from its environment: the file's key is not the one in use.
    rt.update(|s, tx| {
        let mut snap = rubric_app::state::settings_snapshot(&State::open(PathBuf::from("/nonexistent/p.md"), String::new()));
        snap.config_dir = Some(s.config_dir.clone().unwrap());
        snap.key_source = Some("environment".into());
        s.apply_snapshot(snap, tx);
    });
    rt.frame(1.0 / 60.0);
    assert!(rt.find("settings-jev-remove").is_none(), "no file key shown as in use");
    assert!(rt.find("settings-jev-change").is_none(), "no Change while the environment's key is in use");
    // No key anywhere: Change, to set one.
    rt.update(|s, _| s.key_source = Some("none".into()));
    rt.frame(1.0 / 60.0);
    assert!(rt.find("settings-jev-change").is_some());
    // From the file: its row, with Change and Remove.
    rt.update(|s, _| s.key_source = Some("file".into()));
    rt.frame(1.0 / 60.0);
    assert!(rt.find("settings-jev-remove").is_some());
    assert!(rt.find("settings-jev-change").is_some());

    // The typed key is hidden until Show.
    click_settings(&mut rt, "settings-jev-change");
    type_settings(&mut rt, "jev_typed_8888");
    let secure = |rt: &Runtime<rubric_app::settings::SettingsState>| {
        let path = rt.elements().into_iter().find(|e| e.key.as_deref() == Some("settings-jev-input")).expect("the key's field").path;
        rt.element_is_secure(&path)
    };
    assert_eq!(rt.state.key_edit.text, "jev_typed_8888");
    assert!(secure(&rt), "secure while typed");
    click_settings(&mut rt, "settings-jev-show");
    assert!(rt.state.key_revealed, "Show reveals it");
    assert!(secure(&rt), "still a secure field, shown in plain text");

    // Saving asks the main window to ask the server again.
    let asked = std::rc::Rc::new(std::cell::Cell::new(0));
    let a = asked.clone();
    rt.update(move |s, _| s.on_key_changed = Some(Box::new(move || a.set(a.get() + 1))));
    click_settings(&mut rt, "settings-jev-save");
    assert_eq!(asked.get(), 1);
    std::fs::remove_dir_all(&cfg).unwrap();
}

#[test]
fn settings_asks_the_server_for_its_key_source_and_drops_answers_from_a_site_left() {
    let (mut rt, root, _cfg, _a, site_b) = two_sites_runtime("settings-reqs", 1200.0);
    let (client, sent) = rubric_app::lsp::Client::recording();
    rt.update(move |s, _| {
        s.client = Some(client);
        rubric_app::state::open_settings(s);
    });
    let msgs: Vec<Value> = std::iter::from_fn(|| sent.try_recv().ok()).collect();
    let key_req = msgs.iter().find(|m| m["method"] == "rubric/jevKey").expect("rubric/jevKey asked").clone();
    assert!(msgs.iter().any(|m| m["method"] == "rubric/drafter"), "rubric/drafter asked");
    rubric_app::state::incoming(&mut rt.state, rubric_app::lsp::Incoming::Response { id: key_req["id"].as_i64().unwrap(), result: Ok(json!({ "source": "environment" })) });
    assert_eq!(rubric_app::state::settings_snapshot(&rt.state).key_source.as_deref(), Some("environment"));

    // Asked again, then the site changes before the answers come: they are dropped.
    rt.update(|s, _| rubric_app::state::open_settings(s));
    let again: Vec<Value> = std::iter::from_fn(|| sent.try_recv().ok()).collect();
    let key2 = again.iter().find(|m| m["method"] == "rubric/jevKey").unwrap()["id"].as_i64().unwrap();
    let drafter2 = again.iter().find(|m| m["method"] == "rubric/drafter").unwrap()["id"].as_i64().unwrap();
    let b = site_b.clone();
    rt.update(move |s, tx| assert!(rubric_app::sites::switch_to_site(s, b, tx)));
    let models_before = rt.state.settings_models.clone();
    rubric_app::state::incoming(&mut rt.state, rubric_app::lsp::Incoming::Response { id: key2, result: Ok(json!({ "source": "file" })) });
    rubric_app::state::incoming(&mut rt.state, rubric_app::lsp::Incoming::Response { id: drafter2, result: Ok(json!({ "models": ["old-site-model"], "efforts": ["low"] })) });
    assert_eq!(rt.state.jev_key_source, None, "the old site's answer is not taken");
    assert_eq!(rt.state.settings_models, models_before);
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn a_rescue_of_one_post_is_never_taken_for_another_posts_with_a_numbered_name() {
    let (mut rt, _sent, dir, _home, first, _second) = site_runtime("s9-rescue-names");
    // `first-2.md` is a post of its own, with a rescue of its own.
    let other = dir.join("pages/posts/first-2.md");
    std::fs::write(&other, "---\ntitle: Other\n---\n\nOther body.\n").unwrap();
    let other_rescue = rubric_app::state::unsaved_path(&other);
    std::fs::create_dir_all(other_rescue.parent().unwrap()).unwrap();
    std::fs::write(&other_rescue, "the other post's writing\n").unwrap();

    assert!(rubric_app::state::unsaved_copies(&first).is_empty(), "first has no rescue");
    rt.ime(Ime::Commit("Typed.\n".into()));
    rt.frame(1.0 / 60.0);
    std::fs::write(&first, "---\ntitle: Disk\n---\n\nElsewhere.\n").unwrap();
    rubric_app::state::shut(&mut rt.state);
    let mut rt2 = reopen(&first);
    rt2.ime(Ime::Commit("Typed again.\n".into()));
    rt2.frame(1.0 / 60.0);
    std::fs::write(&first, "---\ntitle: Disk two\n---\n\nElsewhere.\n").unwrap();
    rubric_app::state::shut(&mut rt2.state);

    assert_eq!(rubric_app::state::unsaved_copies(&first).len(), 2);
    assert!(rubric_app::state::unsaved_copies(&first).iter().all(|p| *p != other_rescue));
    assert_eq!(std::fs::read_to_string(&other_rescue).unwrap(), "the other post's writing\n", "never written over");
    assert_eq!(rubric_app::state::unsaved_copies(&other), vec![other_rescue.clone()]);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_date_typed_and_not_yet_read_is_saved_when_the_window_closes() {
    let (mut rt, _sent, dir, _home, first, _second) = site_runtime("s9-date-close");
    rt.update(|s, _| s.date_typed = Some("July 4, 2026".into()));
    rubric_app::state::shut(&mut rt.state);
    assert!(std::fs::read_to_string(&first).unwrap().contains("date: 2026-07-04\n"));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Rests the pointer on the control whose tip is anchored at `anchor`, and returns the shown
/// tip's rect and the control's.
fn rest_for_tip(rt: &mut Runtime<State>, anchor: &str) -> ([f32; 4], [f32; 4]) {
    let at = rect_of(rt, anchor);
    rt.pointer_move(at[0] + at[2] / 2.0, at[1] + at[3] / 2.0);
    for _ in 0..40 {
        rt.frame(1.0 / 60.0);
    }
    let (_, tip) = shown_tip(rt).unwrap_or_else(|| panic!("a tip for {anchor}"));
    (tip, rect_of(rt, anchor))
}

/// A tip level with its control: beside it, the same middle down; under or over it, the same
/// middle across. On whole points, and never over the control.
fn assert_level(rt: &mut Runtime<State>, anchor: &str) {
    let (tip, at) = rest_for_tip(rt, anchor);
    let beside = tip[0] + tip[2] <= at[0] || tip[0] >= at[0] + at[2];
    let under = tip[1] >= at[1] + at[3] || tip[1] + tip[3] <= at[1];
    assert!(beside || under, "{anchor}: {tip:?} over its control {at:?}");
    let axis = if beside { 1 } else { 0 };
    let (mid, control) = (tip[axis] + tip[axis + 2] / 2.0, at[axis] + at[axis + 2] / 2.0);
    assert!((mid - control).abs() <= 0.5, "{anchor}: tip's middle {mid}, control's {control}");
    assert_eq!(tip[1], tip[1].round(), "{anchor}: on a whole point");
}

#[test]
fn a_tip_beside_its_control_is_level_with_it_in_the_toolbar_drawer_a_panel_and_the_status_line() {
    // The status line, at the window's foot: a stopped page's Reload (David, O22). A draft's
    // actions there are words, with no tip.
    let (mut rt, _sent) = on_line(NEW, 1);
    rt.update(|s, _| s.page_life.stopped = true);
    rt.frame(1.0 / 60.0);
    assert_level(&mut rt, "tip-at-status-action");
    // The toolbar, at its top: a tip to the right and one to the left.
    assert_level(&mut rt, "tip-at-toolbar-drawer");
    assert_level(&mut rt, "tip-at-toolbar-settings");
    // A panel: View's stepper, whose tip, under it, has two rows.
    let view = rect_of(&rt, "tip-at-toolbar-view");
    rt.pointer_down(view[0] + view[2] / 2.0, view[1] + view[3] / 2.0);
    rt.pointer_up(view[0] + view[2] / 2.0, view[1] + view[3] / 2.0);
    for _ in 0..30 {
        rt.frame(1.0 / 60.0);
    }
    let stepper = rt.elements().into_iter().filter_map(|e| e.key).find(|k| k.starts_with("tip-at-") && k.ends_with("-dec")).expect("a stepper's -");
    assert_level(&mut rt, &stepper);
    let rows = rt.state.tips.over.as_ref().map(|(_, t)| t.rows.len());
    assert_eq!(rows, Some(1), "the stepper's tip is its name alone, no keys");

    // A tip beside its control of two rows: still level, on whole points.
    rt.update(|s, _| {
        s.tips.over = Some(("toolbar-settings".into(), rubric_app::tip::Tip::new("One").row("Two").side(rune::Side::Left)));
    });
    rt.frame(1.0 / 60.0);
    let (_, tip) = shown_tip(&rt).expect("the two-row tip");
    assert_eq!(rubric_app::tip::height(&rt.state.tips.over.as_ref().unwrap().1), tip[3], "height() is the laid-out height");
    let at = rect_of(&rt, "tip-at-toolbar-settings");
    assert!(((tip[1] + tip[3] / 2.0) - (at[1] + at[3] / 2.0)).abs() <= 0.5 && tip[1] == tip[1].round(), "{tip:?} {at:?}");

    // The drawer.
    let (mut rt, _sent, dir) = drawer_with_rows("s11-tip-level");
    settle_slide(&mut rt);
    assert_level(&mut rt, "tip-at-drawer-new-post");
    assert_level(&mut rt, "tip-at-drawer-gear");
    std::fs::remove_dir_all(&dir).unwrap();
}

// Before sitting 11: nothing waits on an animation.

/// What one frame draws, element by element: its place, opacity, scale and colors. Elements
/// still leaving count as drawn: a fade out is motion too.
fn drawn<S: 'static>(rt: &Runtime<S>) -> Vec<String> {
    let r = |v: f32| (v * 10.0).round() / 10.0;
    rt.elements().into_iter()
        .map(|e| format!("{} {:?} [{} {} {} {}] o{} s{} {:?} {:?} {:?}{}",
            e.key.clone().unwrap_or_else(|| e.path.clone()), e.text,
            r(e.rect[0]), r(e.rect[1]), r(e.rect[2]), r(e.rect[3]), r(e.opacity), r(e.scale),
            e.fill, e.border_color, e.text_color, if e.exiting { " exiting" } else { "" }))
        .collect()
}

/// What differs between the frame an action drew first, the third, and the frame once still.
fn moved_after<S: 'static>(rt: &mut Runtime<S>) -> Vec<String> {
    let first = drawn(rt);
    rt.frame(1.0 / 60.0);
    rt.frame(1.0 / 60.0);
    let third = drawn(rt);
    for _ in 0..40 {
        rt.frame(1.0 / 60.0);
    }
    let still = drawn(rt);
    let diff = |a: &Vec<String>, b: &Vec<String>, when: &str| -> Vec<String> {
        let gone = a.iter().filter(|x| !b.contains(x)).map(|x| format!("{when} -{x}"));
        let came = b.iter().filter(|x| !a.contains(x)).map(|x| format!("{when} +{x}"));
        gone.chain(came).collect()
    };
    let mut out = diff(&first, &third, "1→3");
    out.extend(diff(&first, &still, "1→still"));
    out
}

/// Opens with `open` and checks the frame it drew first is the frame drawn once still.
fn whole_at_once<S: 'static>(rt: &mut Runtime<S>, what: &str, key: &str) {
    assert!(rt.elements().iter().any(|e| e.key.as_deref() == Some(key) && !e.exiting), "{what}: {key} is drawn in the first frame");
    let moved = moved_after(rt);
    assert!(moved.is_empty(), "{what} moved after its first frame:\n{}", moved.join("\n"));
}

/// Closes with `close` and checks nothing is left leaving in the next frame.
fn gone_at_once<S: 'static>(rt: &mut Runtime<S>, what: &str, key: &str) {
    let left: Vec<String> = rt.elements().into_iter().filter(|e| e.exiting).map(|e| e.key.clone().unwrap_or(e.path)).collect();
    assert!(left.is_empty(), "{what}: still leaving after it closed: {left:?}");
    assert!(rt.find(key).is_none(), "{what}: {key} is gone");
}

#[test]
fn every_menu_is_drawn_whole_in_the_frame_that_opens_it_and_gone_in_the_frame_that_closes_it() {
    // View.
    let mut rt = runtime("# Hi\n\nbody", 0);
    settle(&mut rt);
    let (x, y) = rt.find("toolbar-view").unwrap();
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(1.0 / 60.0);
    whole_at_once(&mut rt, "View", "panel-0");
    press(&mut rt, Key::Escape);
    gone_at_once(&mut rt, "View", "panel-0");

    // A line's menu, the drafter's panel beside it, and each closing.
    let (mut rt, _sent) = with_menu(NEW, 1, json!({ "words": "a tide clock", "drafter": "opus, low" }));
    whole_at_once(&mut rt, "a line's menu", "panel-0");
    let (mut rt, sent) = (rt, _sent);
    press(&mut rt, Key::Right);
    assert!(moved_after(&mut rt).is_empty(), "nothing moves while the drafter's panel is asked for");
    for m in std::iter::from_fn(|| sent.try_recv().ok()).collect::<Vec<_>>() {
        let result = match m["method"].as_str() {
            Some("rubric/harnesses") => json!([{ "name": "claude", "version": "2.1" }]),
            Some("rubric/drafter") => json!({ "harness": "claude", "model": "opus", "effort": "low", "short": "opus, low",
                "harnesses": ["claude"], "models": ["opus", "sonnet"], "efforts": ["low"] }),
            _ => continue,
        };
        rt.update(|s, tx| {
            rubric_app::state::incoming(s, Incoming::Response { id: m["id"].as_i64().unwrap(), result: Ok(result) });
            rubric_app::state::follow_up(s, tx);
        });
    }
    rt.frame(1.0 / 60.0);
    assert_eq!(top(&rt).as_deref(), Some("drafter"));
    whole_at_once(&mut rt, "the drafter's panel", "panel-1");
    press(&mut rt, Key::Escape);
    gone_at_once(&mut rt, "the drafter's panel", "panel-1");
    press(&mut rt, Key::Escape);
    gone_at_once(&mut rt, "a line's menu", "panel-0");

    // A post's menu in the drawer, and the site's form.
    let (mut rt, _sent, dir, home, first, second) = site_runtime("whole");
    cmd_key(&mut rt, 'o', false);
    settle(&mut rt);
    rt.update(move |s, _| s.site_pages = rubric_app::state::SitePages::parse(&pages_reply(&home, &first, &second)));
    settle(&mut rt);
    let (x, y) = rt.find("drawer-row-2").unwrap();
    rt.secondary_down(x, y);
    rt.secondary_up(x, y);
    rt.frame(1.0 / 60.0);
    whole_at_once(&mut rt, "a post's menu", "panel-0");
    press(&mut rt, Key::Escape);
    gone_at_once(&mut rt, "a post's menu", "panel-0");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_tip_is_drawn_whole_in_the_frame_it_shows() {
    let mut rt = runtime("# Hi\n\nbody", 0);
    settle(&mut rt);
    let (x, y) = rt.find("toolbar-view").unwrap();
    rt.pointer_move(x, y);
    for _ in 0..120 {
        rt.frame(1.0 / 60.0);
        if rt.find("tip").is_some() {
            break;
        }
    }
    whole_at_once(&mut rt, "a tip", "tip");
    rt.pointer_move(x, y + 200.0);
    rt.frame(1.0 / 60.0);
    gone_at_once(&mut rt, "a tip", "tip");
}

#[test]
fn a_tool_looked_at_again_in_the_drafters_panel_draws_its_list_whole_and_asks_nothing() {
    let (mut rt, sent) = with_menu(NEW, 1, json!({ "words": "a tide clock", "drafter": "opus, low" }));
    press(&mut rt, Key::Right);
    let offer = |m: &[&str], e: &[&str]| json!({ "harness": "claude", "model": "opus", "effort": "low", "short": "opus, low",
        "models": m, "efforts": e, "suggested": null, "steps": m.iter().map(|x| (x.to_string(), json!(e))).collect::<serde_json::Map<_, _>>() });
    let claude = offer(&["opus", "sonnet"], &["low", "high"]);
    let opencode = offer(&["openai/gpt-6", "openai/gpt-6-fast"], &["medium"]);
    let reply = |rt: &mut Runtime<State>, body: &Value| {
        for m in std::iter::from_fn(|| sent.try_recv().ok()).collect::<Vec<_>>() {
            match m["method"].as_str() {
                Some("rubric/harnesses") => answer(rt, &m, json!([{ "name": "claude", "version": "2.1" }, { "name": "opencode", "version": "1.2" }])),
                Some("rubric/drafter") => answer(rt, &m, body.clone()),
                _ => {}
            }
        }
    };
    reply(&mut rt, &claude);
    // Both tools' lists kept: OpenCode looked at once, then back to Claude Code.
    click(&mut rt, "drafter-tool-opencode");
    reply(&mut rt, &opencode);
    click(&mut rt, "drafter-tool-claude");
    reply(&mut rt, &claude);

    for (tool, want) in [("opencode", "drafter-model-opencode-openai/gpt-6"), ("claude", "drafter-model-claude-opus")] {
        click(&mut rt, &format!("drafter-tool-{tool}"));
        assert!(sent_to(&sent, "rubric/drafter").is_empty(), "{tool}: kept, nothing asked");
        assert!(model_rows(&rt).contains(&want.to_string()), "{tool}: its list whole at the press: {:?}", model_rows(&rt));
    }
    let c = chooser_of(&rt).unwrap();
    assert!(c.models.as_ref().is_some_and(|m| m.contains(&"opus".to_string())) && c.meter().is_some(), "{c:?}");
}

#[test]
fn a_tool_chosen_again_in_settings_draws_its_list_whole_ticked_in_view_and_the_answer_draws_nothing() {
    let cfg = config("s11-models-whole");
    let mut rt = settings_runtime(&cfg, false);
    open_drafting(&mut rt);
    let many: Vec<String> = (0..30).map(|i| format!("openai/model-{i}")).collect();
    let kept = rubric_app::draft::Kept { models: many.clone(), efforts: vec!["medium".into(), "high".into()], suggested: Some("openai/model-20".into()), ..Default::default() };
    let k = kept.clone();
    rt.update(move |s, tx| {
        let mut snap = rubric_app::state::settings_snapshot(&State::open(PathBuf::from("/nonexistent/p.md"), String::new()));
        snap.config_dir = s.config_dir.clone();
        snap.has_server = true;
        snap.tools = rubric_app::draft::Tool::list(&json!([{ "name": "claude", "version": "2.1" }, { "name": "opencode", "version": "1.2" }]));
        snap.harness = "claude".into();
        snap.model = Some("opus".into());
        snap.effort = Some("low".into());
        snap.models = vec!["opus".into(), "sonnet".into()];
        snap.efforts = vec!["low".into(), "high".into()];
        snap.models_by_tool.insert("claude".into(), rubric_app::draft::Kept { models: snap.models.clone(), efforts: snap.efforts.clone(), suggested: None, ..Default::default() });
        snap.models_by_tool.insert("opencode".into(), k);
        s.apply_snapshot(snap, tx);
        s.on_drafter_query = Some(Box::new(|_, _| {}));
    });
    settle_any(&mut rt);

    // OpenCode looked at: its kept list at once, open at its top with the keys on its first row,
    // not at the model it offers first; Claude Code stays the choice.
    click_settings(&mut rt, "settings-tool-opencode");
    assert_eq!((rt.state.harness.as_str(), rt.state.model.as_deref(), rt.state.effort.as_deref()), ("claude", Some("opus"), Some("low")));
    assert!(rt.state.chooser().models.as_ref().is_some_and(|m| *m == many));
    assert_eq!(rt.state.chooser().first.as_deref(), Some("openai/model-0"));
    assert_eq!(rt.state.nav.model_at, 0);
    settle_any(&mut rt);
    let list = rect_in(&rt, "settings-models-scroll");
    let row = rect_in(&rt, &rubric_app::chooser::model_key("settings", "opencode", "openai/model-0"));
    assert!(row[1] >= list[1] && row[1] + row[3] <= list[1] + list[3], "first row {row:?} outside the list {list:?}");

    // The main window's answer says the same: nothing drawn changes.
    let still = drawn(&rt);
    let mut snap = rubric_app::state::settings_snapshot(&State::open(PathBuf::from("/nonexistent/p.md"), String::new()));
    snap.config_dir = rt.state.config_dir.clone();
    snap.has_server = true;
    snap.tools = rt.state.tools.clone();
    snap.harness = "claude".into();
    snap.model = Some("opus".into());
    snap.effort = Some("low".into());
    snap.models = rt.state.models.clone();
    snap.efforts = rt.state.efforts.clone();
    snap.models_by_tool = rt.state.models_by_tool.clone();
    snap.key_source = rt.state.key_source.clone();
    let changed = rt.update_if(move |s, tx| s.apply_snapshot(snap, tx));
    rt.frame(1.0 / 60.0);
    assert!(!changed, "an answer that changes nothing asks for no frame");
    assert_eq!(drawn(&rt), still);
    std::fs::remove_dir_all(&cfg).unwrap();
}

fn settle_any<S: 'static>(rt: &mut Runtime<S>) {
    for _ in 0..30 {
        rt.frame(1.0 / 60.0);
    }
}

fn rect_in<S: 'static>(rt: &Runtime<S>, key: &str) -> [f32; 4] {
    rt.elements().into_iter().find(|e| e.key.as_deref() == Some(key) && !e.exiting).unwrap_or_else(|| panic!("no {key}")).rect
}

/// Every element's place, by key, for those with keys.
fn places<S: 'static>(rt: &Runtime<S>) -> std::collections::BTreeMap<String, [f32; 4]> {
    rt.elements().into_iter().filter(|e| !e.exiting).filter_map(|e| e.key.clone().map(|k| (k, e.rect))).collect()
}

#[test]
fn opening_the_keys_field_leaves_every_row_where_it_was_and_no_field_has_a_colored_outline() {
    let cfg = config("s11-key-field");
    let mut rt = settings_runtime(&cfg, false);
    settle_any(&mut rt);
    let before = places(&rt);
    let field_row = rect_in(&rt, "settings-jev-value");
    press_settings_named(&mut rt, "Change key");
    settle_any(&mut rt);
    assert!(rt.state.key_editing);
    let input = rect_in(&rt, "settings-jev-input");
    assert!(input[1] >= field_row[1] - 6.0 && input[1] + input[3] <= field_row[1] + field_row[3] + 6.0, "the field is on the key's row");
    let under = |r: &[f32; 4]| r[1] >= field_row[1] + field_row[3];
    let after = places(&rt);
    for (k, r) in before.iter().filter(|(_, r)| under(r)) {
        if let Some(now) = after.get(k) {
            assert_eq!(now, r, "{k} moved when the key's field opened");
        }
    }
    let accent = rt.state.look.palette.accent;
    let outlined: Vec<String> = rt.elements().into_iter().filter(|e| e.border_color == Some(accent)).map(|e| e.key.unwrap_or(e.path)).collect();
    assert!(outlined.is_empty(), "accent borders: {outlined:?}");
    std::fs::remove_dir_all(&cfg).unwrap();
}

#[test]
fn renaming_a_post_in_the_drawer_keeps_its_row_and_words_in_place() {
    let (mut rt, _sent, dir, home, first, second) = site_runtime("s11-rename");
    cmd_key(&mut rt, 'o', false);
    settle(&mut rt);
    rt.update(move |s, _| s.site_pages = rubric_app::state::SitePages::parse(&pages_reply(&home, &first, &second)));
    settle(&mut rt);
    let row = rect_of(&rt, "drawer-row-2");
    let title = rect_of(&rt, "drawer-title-2");
    rt.update(|s, tx| rubric_app::drawer::open_post_menu(s, 2, tx));
    rt.frame(1.0 / 60.0);
    press(&mut rt, Key::Enter);
    settle(&mut rt);
    assert!(rt.state.drawer.renaming_uri.is_some());
    assert_eq!(rect_of(&rt, "drawer-row-2"), row, "the row keeps its height");
    let field = rect_of(&rt, "drawer-rename");
    assert_eq!([field[0], field[1], field[3]], [title[0], title[1], title[3]], "the words stay where they were");
    let accent = rt.state.look.palette.accent;
    assert!(!rt.elements().into_iter().any(|e| e.border_color == Some(accent)), "no accent border");
    let _ = std::fs::remove_dir_all(dir);
}

// A press outside what is open closes it, as Esc does, and does nothing else; the next acts.

/// A primary press and release at `(x, y)`, then the frame.
fn tap(rt: &mut Runtime<State>, x: f32, y: f32) {
    rt.pointer_move(x, y);
    rt.frame(1.0 / 60.0);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(1.0 / 60.0);
    rt.frame(1.0 / 60.0);
}

/// A point on the writing's lowest line in view: a press there would move the caret.
fn on_writing(rt: &Runtime<State>) -> (f32, f32) {
    let r = rect_of(rt, "editor");
    let v = rect_of(rt, "writing");
    (r[0] + 20.0, (r[1] + r[3]).min(v[1] + v[3]) - 14.0)
}

/// What a press could change besides closing: the caret, the text, the drawer, View.
fn untouched(rt: &Runtime<State>) -> (usize, String, bool, bool) {
    (rt.state.edit.focus, rt.state.edit.text.clone(), rt.state.drawer.open, rubric_app::toolbar::view_open(&rt.state))
}

/// A menu's line near the top and the last line far under any panel.
const LINES: &str = "first line here\n\n::: new: a tide clock\n:::\n\none\n\ntwo\n\nthree\n\nfour\n\nfive\n\nsix\n\nlast line here";

#[test]
fn a_press_outside_a_lines_menu_closes_it_and_the_next_press_acts() {
    for target in ["writing", "toolbar"] {
        let (mut rt, sent) = with_menu(LINES, 2, json!({ "words": "a tide clock", "drafter": "opus, low" }));
        settle(&mut rt);
        let before = untouched(&rt);
        let (x, y) = if target == "writing" { on_writing(&rt) } else { rt.find("toolbar-drawer").unwrap() };
        tap(&mut rt, x, y);
        assert!(rt.state.panels.is_empty(), "{target}: closed");
        assert_eq!(untouched(&rt), before, "{target}: nothing else");
        assert!(drafts(&sent).is_empty(), "{target}: nothing sent");
        tap(&mut rt, x, y);
        assert_ne!(untouched(&rt), before, "{target}: the next press acts");
    }
}

#[test]
fn a_press_outside_a_lines_second_panel_closes_both_and_sends_nothing() {
    let (mut rt, sent) = with_menu(LINES, 2, json!({ "words": "a tide clock", "drafter": "opus, low" }));
    press(&mut rt, Key::Right);
    for m in std::iter::from_fn(|| sent.try_recv().ok()).collect::<Vec<_>>() {
        match m["method"].as_str() {
            Some("rubric/harnesses") => answer(&mut rt, &m, json!([{ "name": "claude", "version": "2.1" }])),
            Some("rubric/drafter") => answer(&mut rt, &m, json!({ "harness": "claude", "model": "opus", "models": ["opus"], "efforts": ["low"] })),
            _ => {}
        }
    }
    settle(&mut rt);
    assert_eq!(rt.state.panels.len(), 2);
    let before = untouched(&rt);
    let (x, y) = on_writing(&rt);
    tap(&mut rt, x, y);
    assert!(rt.state.panels.is_empty());
    assert_eq!(untouched(&rt), before);
    assert!(std::iter::from_fn(|| sent.try_recv().ok()).all(|m| m["method"] != "rubric/draft" && m["method"] != "rubric/setDrafter"));
}

#[test]
fn a_press_outside_view_closes_it_and_does_nothing_else() {
    let mut rt = runtime(LINES, 0);
    settle(&mut rt);
    click(&mut rt, "toolbar-view");
    assert!(rubric_app::toolbar::view_open(&rt.state));
    let (x, y) = rt.find("toolbar-drawer").unwrap();
    tap(&mut rt, x, y);
    settle(&mut rt);
    assert!(!rubric_app::toolbar::view_open(&rt.state));
    assert!(!rt.state.drawer.open, "the drawer's button under the press did nothing");
    tap(&mut rt, x, y);
    assert!(rt.state.drawer.open, "the next press acts");
}

#[test]
fn a_press_outside_post_details_closes_them_and_does_nothing_else() {
    let mut rt = runtime(&format!("---\ntitle: Walk\n---\n\n{LINES}"), 30);
    settle(&mut rt);
    cmd_key(&mut rt, 'i', true);
    settle(&mut rt);
    assert!(rubric_app::post::open(&rt.state));
    let before = untouched(&rt);
    let (x, y) = on_writing(&rt);
    tap(&mut rt, x, y);
    assert!(!rubric_app::post::open(&rt.state));
    assert_eq!(untouched(&rt), before);
}

/// The drawer open on `site_runtime`'s pages.
fn drawer_open(name: &str) -> (Runtime<State>, PathBuf, PathBuf) {
    let (mut rt, _sent, dir, home, first, second) = site_runtime(name);
    cmd_key(&mut rt, 'o', false);
    settle(&mut rt);
    let s2 = second.clone();
    rt.update(move |s, _| s.site_pages = rubric_app::state::SitePages::parse(&pages_reply(&home, &first, &s2)));
    settle(&mut rt);
    (rt, dir, second)
}

#[test]
fn a_press_outside_a_posts_menu_closes_it_and_does_nothing_else() {
    // On the toolbar: the menu and the drawer close; View does not open.
    let (mut rt, dir, _) = drawer_open("s11-out-menu");
    rt.update(|s, tx| rubric_app::drawer::open_post_menu(s, 2, tx));
    settle(&mut rt);
    let (x, y) = rt.find("toolbar-view").unwrap();
    tap(&mut rt, x, y);
    settle(&mut rt);
    assert!(!rubric_app::drawer::menu_open(&rt.state) && !rt.state.drawer.open);
    assert!(!rubric_app::toolbar::view_open(&rt.state));
    let _ = std::fs::remove_dir_all(dir);
    // On another row: the menu closes; that post does not open.
    let (mut rt, dir, _) = drawer_open("s11-out-menu-row");
    let path = rt.state.path.clone();
    rt.update(|s, tx| rubric_app::drawer::open_post_menu(s, 2, tx));
    settle(&mut rt);
    let (x, y) = rt.find("drawer-row-0").unwrap();
    tap(&mut rt, x, y);
    assert!(!rubric_app::drawer::menu_open(&rt.state) && rt.state.drawer.open);
    assert_eq!(rt.state.path, path);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_press_outside_the_delete_step_closes_it_and_deletes_nothing() {
    let (mut rt, dir, second) = drawer_open("s11-out-delete");
    rt.update(|s, tx| rubric_app::drawer::open_delete_for_row(s, 2, tx));
    settle(&mut rt);
    assert!(rubric_app::drawer::menu_open(&rt.state));
    let before = untouched(&rt);
    let (x, y) = (600.0, 400.0);
    tap(&mut rt, x, y);
    settle(&mut rt);
    assert!(!rubric_app::drawer::menu_open(&rt.state));
    assert!(second.exists(), "nothing deleted");
    assert_eq!(untouched(&rt).0, before.0);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_press_in_the_main_window_closes_site_settings_and_does_nothing_else() {
    let (mut rt, dir, _) = drawer_open("s11-out-form");
    let (x, y) = named(&rt, "Site settings").unwrap();
    tap(&mut rt, x, y);
    assert!(rt.state.site_settings.open);
    let (x, y) = rt.find("toolbar-view").unwrap();
    tap(&mut rt, x, y);
    settle(&mut rt);
    assert!(!rt.state.site_settings.open);
    assert!(!rubric_app::toolbar::view_open(&rt.state), "View under the press did nothing");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_press_in_the_main_window_closes_settings_and_does_nothing_else() {
    let mut rt = runtime(LINES, 0);
    settle(&mut rt);
    let opened = settings_opened(&mut rt);
    let closed = std::rc::Rc::new(std::cell::Cell::new(0));
    let c = closed.clone();
    rt.update(move |s, _| s.on_close_settings = Some(Box::new(move || c.set(c.get() + 1))));
    cmd_key(&mut rt, ',', false);
    assert_eq!(opened.get(), 1);
    for (x, y) in [on_writing(&rt), rt.find("toolbar-drawer").unwrap()] {
        if !rt.state.settings_open {
            cmd_key(&mut rt, ',', false);
        }
        let before = untouched(&rt);
        tap(&mut rt, x, y);
        assert!(!rt.state.settings_open);
        assert_eq!(untouched(&rt), before, "nothing else");
        assert!(editor_focused(&rt), "the writing keeps the keys");
    }
    assert_eq!(closed.get(), 2, "each press closed Settings");
    // Settings closed by its own Esc: the next press acts.
    let (x, y) = on_writing(&rt);
    let caret = rt.state.edit.focus;
    tap(&mut rt, x, y);
    assert_ne!(rt.state.edit.focus, caret);
}

#[test]
fn a_press_in_the_page_while_something_is_open_closes_it_and_the_page_never_has_it() {
    let mut rt = runtime(LINES, 0);
    settle(&mut rt);
    assert!(!rubric_app::state::covered(&rt.state), "nothing open: the page's press is the page's");
    // Settings.
    let _opened = settings_opened(&mut rt);
    cmd_key(&mut rt, ',', false);
    assert!(rubric_app::state::covered(&rt.state));
    rt.update(|s, tx| rubric_app::state::page_pressed_covered(s, tx));
    rt.frame(1.0 / 60.0);
    assert!(!rt.state.settings_open && !rt.state.page_has_keys);
    // A line's menu.
    let (mut rt, _sent) = with_menu(LINES, 2, json!({ "words": "a tide clock", "drafter": "opus, low" }));
    assert!(rubric_app::state::covered(&rt.state));
    rt.update(|s, tx| rubric_app::state::page_pressed_covered(s, tx));
    rt.frame(1.0 / 60.0);
    assert!(rt.state.panels.is_empty() && !rt.state.page_has_keys);
    assert!(!rubric_app::state::covered(&rt.state));
}

/// Sites with two sites on the list.
fn sites_open(name: &str) -> (Runtime<State>, PathBuf) {
    let cfg = config(name);
    let root = cfg.join("sites");
    std::fs::create_dir_all(&root).unwrap();
    let a = make_temp_site(&root, "low-tide", "Low Tide", "paper", "Coast walk");
    let b = make_temp_site(&root, "kiln", "Kiln & Clay", "terminal", "Ash glaze");
    let mut list = Vec::new();
    rubric_app::sites::upsert_site(&mut list, a, "Low Tide".into(), 200);
    rubric_app::sites::upsert_site(&mut list, b, "Kiln & Clay".into(), 100);
    let mut s = State::open_sites(list, Some(cfg.clone()));
    s.width = 1200.0;
    s.height = 800.0;
    s.sites.default_parent = root;
    let mut rt = Runtime::with_text(s, rubric_app::view, (1200.0, 800.0), Env::new(false, 1.0), rubric_app::fonts::text_system());
    rt.on_key = Some(rubric_app::editor::window_key);
    rt.frame(0.0);
    settle(&mut rt);
    (rt, cfg)
}

#[test]
fn a_press_outside_sites_sheet_or_tile_menu_closes_it_and_opens_no_site() {
    let (mut rt, cfg) = sites_open("s11-out-sites");
    rt.update(|s, tx| rubric_app::sites::open_new_site_sheet(s, tx));
    settle(&mut rt);
    assert!(rt.state.sites.sheet.is_some());
    let (x, y) = rt.find("site-tile-1").unwrap();
    tap(&mut rt, x, y);
    assert!(rt.state.sites.sheet.is_none());
    assert!(rt.state.sites.open, "the tile under the press opened no site");
    rt.update(|s, tx| rubric_app::sites::open_tile_menu(s, 0, tx));
    settle(&mut rt);
    assert!(rubric_app::sites::menu_open(&rt.state));
    tap(&mut rt, x, y);
    assert!(!rubric_app::sites::menu_open(&rt.state));
    assert!(rt.state.sites.open, "the tile under the press opened no site");
    // Settings opened from Sites: a press on a tile closes it and opens no site.
    let _opened = settings_opened(&mut rt);
    cmd_key(&mut rt, ',', false);
    assert!(rt.state.settings_open);
    tap(&mut rt, x, y);
    assert!(!rt.state.settings_open);
    assert!(rt.state.sites.open, "the tile under the press opened no site");
    let _ = std::fs::remove_dir_all(cfg);
}

#[test]
fn a_sync_that_hides_the_key_draws_it_hidden() {
    let cfg = config("s11-sync-reveal");
    let mut rt = settings_runtime(&cfg, false);
    let mut snap = rubric_app::state::settings_snapshot(&State::open(PathBuf::from("/nonexistent/p.md"), String::new()));
    snap.config_dir = rt.state.config_dir.clone();
    let first = snap.clone();
    rt.update(move |s, tx| { s.apply_snapshot(first, tx); });
    rt.frame(1.0 / 60.0);
    rt.update(|s, _| s.key_revealed = true);
    rt.frame(1.0 / 60.0);
    // The same snapshot again: only the key's showing changes, and that is drawn.
    let changed = rt.update_if(move |s, tx| s.apply_snapshot(snap, tx));
    assert!(changed, "hiding the key is a change drawn");
    assert!(!rt.state.key_revealed);
    let _ = std::fs::remove_dir_all(&cfg);
}

// Sitting 11, step 0b: David's notes on sections R and S.

#[test]
fn the_drawers_keyed_controls_are_shaded_and_never_ringed() {
    let (mut rt, _sent, dir) = drawer_with_rows("s11b-drawer-keys");
    settle_slide(&mut rt);
    let p = rt.state.look.palette;
    let fill = |rt: &Runtime<State>, key: &str| rt.elements().into_iter().find(|e| e.key.as_deref() == Some(key) && !e.exiting).unwrap_or_else(|| panic!("no {key}")).fill;
    let no_accent = |rt: &Runtime<State>| {
        let ringed: Vec<String> = rt.elements().into_iter().filter(|e| e.border_color == Some(p.accent)).map(|e| e.key.unwrap_or(e.path)).collect();
        assert!(ringed.is_empty(), "accent borders: {ringed:?}");
    };
    // The keys on a row that is not the open post: shaded as hovered; the open post is not.
    rt.pointer_move(1000.0, 700.0);
    let open = rt.state.drawer.selected;
    press(&mut rt, Key::Up);
    assert_eq!((rt.state.drawer.at, rt.state.drawer.selected), (rubric_app::drawer::At::Row, open - 1));
    press(&mut rt, Key::Up);
    assert_eq!((rt.state.drawer.at, rt.state.drawer.selected), (rubric_app::drawer::At::Row, 0));
    rt.frame(1.0 / 60.0);
    assert_eq!(fill(&rt, "drawer-row-0"), p.hover);
    assert_eq!(fill(&rt, &format!("drawer-row-{open}")), p.hover, "the open post has the row's fill");
    no_accent(&rt);
    // The site's name.
    press(&mut rt, Key::Up);
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.drawer.at, rubric_app::drawer::At::Header);
    assert_eq!(fill(&rt, "drawer-site"), p.hover);
    assert_ne!(fill(&rt, "drawer-row-0"), p.hover, "the row left is no longer shaded");
    no_accent(&rt);
    // The palette, Parts, then the gear.
    press(&mut rt, Key::Tab);
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.drawer.at, rubric_app::drawer::At::Palette);
    assert_eq!(fill(&rt, "drawer-theme"), p.hover);
    no_accent(&rt);
    press(&mut rt, Key::Tab);
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.drawer.at, rubric_app::drawer::At::Parts);
    assert_eq!(fill(&rt, "drawer-parts"), p.hover);
    no_accent(&rt);
    press(&mut rt, Key::Tab);
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.drawer.at, rubric_app::drawer::At::Gear);
    assert_eq!(fill(&rt, "drawer-gear"), p.hover);
    no_accent(&rt);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn in_sites_the_keyed_tile_has_an_ink_hairline_and_the_open_site_a_check() {
    let (mut rt, root, _cfg, site_a, _site_b) = two_sites_runtime("s11b-sites-keys", 1200.0);
    let a = std::fs::canonicalize(&site_a).unwrap();
    rt.update(move |s, _| s.current_site = Some(a));
    rt.update(|s, tx| rubric_app::sites::open(s, tx));
    settle_any(&mut rt);
    let p = rt.state.look.palette;
    let open = rt.state.sites.tiles.iter().position(|t| std::fs::canonicalize(&t.path).ok() == std::fs::canonicalize(&site_a).ok()).expect("A's tile");
    let other = 1 - open;
    let border = |rt: &Runtime<State>, key: &str| rt.elements().into_iter().find(|e| e.key.as_deref() == Some(key) && !e.exiting).unwrap_or_else(|| panic!("no {key}")).border_color;
    let present = |rt: &Runtime<State>, key: &str| rt.elements().into_iter().any(|e| e.key.as_deref() == Some(key) && !e.exiting);
    // Opened, the keys are on the open site's tile; its ring sits 3 points outside the card.
    assert_eq!(rt.state.sites.selected, open + 1);
    let (card, ring) = (rect_of(&rt, &format!("site-card-{open}")), rect_of(&rt, &format!("site-ring-{open}")));
    assert_eq!([ring[0] + 3.0, ring[1] + 3.0, ring[2] - 6.0, ring[3] - 6.0], card, "the ring is outside the card");
    let (card_o, tile_o) = (rect_of(&rt, &format!("site-card-{other}")), rect_of(&rt, &format!("site-tile-{other}")));
    assert_eq!([card_o[0], card_o[1], card_o[2]], [tile_o[0], tile_o[1], tile_o[2]], "the card fills its tile, as without a ring");
    assert_eq!(border(&rt, &format!("site-ring-{open}")), Some(p.ink));
    assert_ne!(border(&rt, &format!("site-ring-{other}")), Some(p.ink));
    assert!(present(&rt, &format!("site-current-{open}")) && !present(&rt, &format!("site-current-{other}")), "the check is after the open site's name only");
    // The keys moved to the New site tile: its hairline is ink; the open site keeps its check.
    while rt.state.sites.selected > 0 {
        press(&mut rt, Key::Left);
    }
    rt.frame(1.0 / 60.0);
    assert_eq!(border(&rt, "site-ring-new"), Some(p.ink));
    assert_ne!(border(&rt, &format!("site-ring-{open}")), Some(p.ink));
    assert!(present(&rt, &format!("site-current-{open}")));
    assert!(!rt.elements().into_iter().any(|e| e.border_color == Some(p.accent)), "no accent border");
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn the_keys_save_is_as_tall_as_cancel_and_the_field_lit_or_not_and_takes_a_press_only_when_lit() {
    let cfg = config("s11b-key-save");
    let mut rt = settings_runtime(&cfg, false);
    settle_any(&mut rt);
    press_settings_named(&mut rt, "Change key");
    settle_any(&mut rt);
    let heights = |rt: &Runtime<rubric_app::settings::SettingsState>| ["settings-jev-field", "settings-jev-cancel", "settings-jev-save"].map(|k| rect_in(rt, k)[3]);
    let unlit = heights(&rt);
    assert_eq!(unlit, [unlit[0]; 3], "field, Cancel and Save: {unlit:?}");
    let save = rect_in(&rt, "settings-jev-save");
    rt.pointer_down(save[0] + save[2] / 2.0, save[1] + save[3] / 2.0);
    rt.pointer_up(save[0] + save[2] / 2.0, save[1] + save[3] / 2.0);
    rt.frame(1.0 / 60.0);
    assert!(rt.state.key_editing, "an unlit Save takes no press");
    type_settings(&mut rt, "jev_test_0123");
    settle_any(&mut rt);
    let lit = heights(&rt);
    assert_eq!(lit, unlit, "lit, the same heights");
    click_settings(&mut rt, "settings-jev-save");
    assert!(!rt.state.key_editing);
    assert!(rubric_app::settings::jev_key_path(&cfg).is_file());
    std::fs::remove_dir_all(&cfg).unwrap();
}

// Sitting 11, step 1: the date's picker.

const DATED: &str = "---\ntitle: Three days\ndate: 2026-06-12\ntags: [coast]\n---\n\nThe path.\n";

/// A post with a date, its Post panel open, the server recording.
fn details_open(raw: &str) -> (Runtime<State>, std::sync::mpsc::Receiver<Value>) {
    let mut rt = runtime(raw, 0);
    let (client, sent) = rubric_app::lsp::Client::recording();
    rubric_app::state::connected(&mut rt.state, client);
    rt.frame(1.0 / 60.0);
    while sent.try_recv().is_ok() {}
    cmd_key(&mut rt, 'i', true);
    rt.frame(1.0 / 60.0);
    assert!(rubric_app::post::open(&rt.state));
    (rt, sent)
}

fn date_line(rt: &Runtime<State>) -> Option<String> {
    rubric_app::state::full_text(&rt.state).lines().find(|l| l.starts_with("date:")).map(str::to_string)
}

#[test]
fn the_calendar_opens_a_month_under_the_date_field_and_a_day_pressed_writes_it_and_closes() {
    let (mut rt, _sent) = details_open(DATED);
    click(&mut rt, "date-pick");
    let pk = rt.state.date_picker.expect("the month is open");
    assert_eq!((pk.year, pk.month, pk.day), (2026, 6, 12), "on the post's date");
    let field = rect_of(&rt, "date-pick");
    let month = rect_of(&rt, "date-picker");
    assert!(month[1] >= field[1] + field[3], "under the field: {month:?} {field:?}");
    // The week starts on the system's first day.
    let (d1, d2) = (rect_of(&rt, "date-day-1"), rect_of(&rt, "date-day-2"));
    let pitch = d2[0] - d1[0];
    let left = month[0] + 1.0 + 6.0;
    let start = rubric_app::calendar::week_start();
    let want = (rubric_app::calendar::weekday(2026, 6, 1) + 7 - start) % 7;
    assert_eq!(((d1[0] - left) / pitch).round() as u32, want, "the 1st in its weekday's column");
    // A day pressed: the date written, the month closed, the panel still open.
    click(&mut rt, "date-day-20");
    assert_eq!(date_line(&rt).as_deref(), Some("date: 2026-06-20"));
    assert!(rt.state.date_picker.is_none());
    assert!(rubric_app::post::open(&rt.state));
    // Another month, by its arrow.
    click(&mut rt, "date-pick");
    click(&mut rt, "date-next");
    assert_eq!(rt.state.date_picker.map(|p| (p.year, p.month)), Some((2026, 7)));
    click(&mut rt, "date-day-3");
    assert_eq!(date_line(&rt).as_deref(), Some("date: 2026-07-03"));
}

#[test]
fn the_chosen_day_and_the_chosen_tools_and_models_checks_are_ink_never_the_accent() {
    let (mut rt, _sent) = details_open(DATED);
    click(&mut rt, "date-pick");
    let p = rt.state.look.palette;
    let el = |rt: &Runtime<State>, key: &str| rt.elements().into_iter().find(|e| e.key.as_deref() == Some(key) && !e.exiting).unwrap_or_else(|| panic!("no {key}"));
    assert_eq!(el(&rt, "date-day-12").fill, p.ink, "the post's day is filled in ink");
    let n = el(&rt, "date-day-12-n");
    assert_eq!(n.text_color, Some(p.pane));
    assert_eq!(n.text_style.map(|t| t.weight), Some(400.0));
    assert_ne!(el(&rt, "date-day-13").fill, p.ink);
    assert!(!rt.elements().into_iter().any(|e| e.fill == p.accent || e.text_color == Some(p.accent)), "no accent in the month");

    let cfg = config("u2-checks");
    let mut st = settings_runtime(&cfg, false);
    open_drafting(&mut st);
    st.update(|s, tx| {
        let mut snap = rubric_app::state::settings_snapshot(&State::open(PathBuf::from("/nonexistent/p.md"), String::new()));
        snap.config_dir = s.config_dir.clone();
        snap.has_server = true;
        snap.tools = rubric_app::draft::Tool::list(&json!([{ "name": "claude", "version": "2.1" }]));
        snap.harness = "claude".into();
        snap.model = Some("opus".into());
        snap.models = vec!["opus".into(), "sonnet".into()];
        s.apply_snapshot(snap, tx);
    });
    st.frame(1.0 / 60.0);
    let sp = st.state.look.palette;
    let check = st.elements().into_iter().find(|e| e.key.as_deref() == Some("settings-model-check")).expect("the chosen model's check");
    assert_eq!(check.text_color, Some(sp.ink), "the check is ink");
    let tool = st.elements().into_iter().find(|e| e.key.as_deref() == Some("settings-tool-claude")).expect("the chosen tool");
    assert_eq!(tool.fill, sp.hover, "the chosen tool is shaded");
    assert!(!st.elements().into_iter().any(|e| e.fill == sp.accent || e.border_color == Some(sp.accent)), "no accent in the chooser");
    std::fs::remove_dir_all(&cfg).unwrap();
}

#[test]
fn the_month_takes_the_keys_and_esc_closes_it_alone() {
    let (mut rt, _sent) = details_open(DATED);
    press(&mut rt, Key::Down); // Date
    alt_key(&mut rt, Key::Down);
    assert_eq!(rt.state.date_picker.map(|p| p.day), Some(12), "Alt+Down opens it");
    press(&mut rt, Key::Right);
    press(&mut rt, Key::Down);
    assert_eq!(rt.state.date_picker.map(|p| p.iso()).as_deref(), Some("2026-06-20"));
    press(&mut rt, Key::PageDown);
    assert_eq!(rt.state.date_picker.map(|p| p.iso()).as_deref(), Some("2026-07-20"));
    let before = date_line(&rt);
    press(&mut rt, Key::Escape);
    assert!(rt.state.date_picker.is_none(), "Esc closes the month");
    assert!(rubric_app::post::open(&rt.state), "and only the month");
    assert_eq!(date_line(&rt), before, "nothing written");
    alt_key(&mut rt, Key::Down);
    press(&mut rt, Key::Left);
    press(&mut rt, Key::Enter);
    assert_eq!(date_line(&rt).as_deref(), Some("date: 2026-06-11"));
    assert!(rt.state.date_picker.is_none());
}

#[test]
fn a_press_outside_the_month_closes_it_and_goes_no_further() {
    let (mut rt, _sent) = details_open(DATED);
    click(&mut rt, "date-pick");
    let active = rt.state.panels[0].active;
    let title = rubric_app::state::full_text(&rt.state);
    // On the panel's Title row, which is outside the month.
    let panel = rect_of(&rt, "panel-0");
    rt.pointer_down(panel[0] + 40.0, panel[1] + 20.0);
    rt.pointer_up(panel[0] + 40.0, panel[1] + 20.0);
    rt.frame(1.0 / 60.0);
    assert!(rt.state.date_picker.is_none());
    assert!(rubric_app::post::open(&rt.state));
    assert_eq!(rt.state.panels[0].active, active, "the Title row did not take the press");
    assert_eq!(rubric_app::state::full_text(&rt.state), title);
    // A press in the page closes the month alone too.
    click(&mut rt, "date-pick");
    rt.update(|s, tx| rubric_app::state::page_pressed_covered(s, tx));
    assert!(rt.state.date_picker.is_none());
    assert!(rubric_app::post::open(&rt.state));
}

#[test]
fn a_date_that_cannot_be_read_offers_today_and_one_that_can_says_how_it_reads() {
    let (mut rt, _sent) = details_open(DATED);
    press(&mut rt, Key::Down); // Date
    press(&mut rt, Key::Enter);
    cmd_key(&mut rt, 'a', false);
    rt.frame(1.0 / 60.0);
    rt.ime(Ime::Commit("6/12/2026".into()));
    rt.frame(1.0 / 60.0);
    assert!(rt.find("date-read").is_some(), "a date typed another way shows how it reads");
    cmd_key(&mut rt, 'a', false);
    rt.frame(1.0 / 60.0);
    rt.ime(Ime::Commit("next tuesdya".into()));
    rt.frame(1.0 / 60.0);
    assert!(rt.find("date-read").is_none());
    assert!(rt.find("warn-date-fix").is_none(), "no warning while it is typed");
    press(&mut rt, Key::Enter);
    assert!(rt.find("warn-date-fix").is_some(), "Not a date, once read");
    assert_eq!(date_line(&rt).as_deref(), Some("date: 2026-06-12"), "nothing written");
    click(&mut rt, "warn-fix-date-fix");
    assert_eq!(date_line(&rt), Some(format!("date: {}", rubric_app::posts::today_iso())));
    assert!(rt.find("warn-date-fix").is_none(), "the warning goes with the fix");
    // A post whose date on disk cannot be read opens with the warning.
    let (rt, _sent) = details_open("---\ntitle: T\ndate: early summer\n---\n\nB.\n");
    assert!(rt.find("warn-date-fix").is_some());
}

fn alt_key(rt: &mut Runtime<State>, key: Key) {
    rt.key(KeyEvent { key, mods: Mods { alt: true, ..Mods::default() } });
    rt.frame(1.0 / 60.0);
}

// Sitting 11, step 3: a stepper at its end.

#[test]
fn a_steppers_button_at_its_end_stays_in_place_outlined_in_the_hairline_and_takes_no_press() {
    let mut rt = runtime("---\ntitle: Zoom\n---\n\nThe path.\n", 0);
    rt.frame(1.0 / 60.0);
    let (vx, vy) = rt.find("toolbar-view").unwrap();
    rt.pointer_down(vx, vy);
    rt.pointer_up(vx, vy);
    rt.frame(1.0 / 60.0);
    let c = rt.state.look.palette;
    let info = |rt: &Runtime<State>, k: &str| rt.elements().into_iter().find(|e| e.key.as_deref() == Some(k) && !e.exiting).unwrap_or_else(|| panic!("no {k}"));
    let dec = "row-view-writing-zoom-dec";
    let free = info(&rt, dec);
    assert!(free.border_color.is_none_or(|b| b.a == 0.0), "no outline while it can step");
    for _ in 0..3 {
        rt.key(KeyEvent { key: Key::Command('-'), mods: Mods { cmd: true, ctrl: true, ..Mods::default() } });
        rt.frame(1.0 / 60.0);
    }
    assert_eq!(rt.state.writing_zoom, 80);
    let at_end = info(&rt, dec);
    assert_eq!(at_end.rect, free.rect, "it stays where it was");
    assert_eq!(at_end.border_color, Some(c.line), "outlined in the hairline");
    assert_eq!(at_end.fill.a, 0.0, "no fill");
    assert_ne!(at_end.border_color, Some(c.accent));
    let (x, y) = rt.find(dec).unwrap();
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.writing_zoom, 80, "no press taken");
    assert!(rubric_app::toolbar::view_open(&rt.state));
}

// Sitting 11, step 2: the Draft strip above the page.

const DRAFTED: &str = "---\ntitle: Three days\ndate: 2026-06-12\ndraft: true\n---\n\nThe path.\n";
const BAND: i32 = rubric_app::band::HEIGHT as i32;

#[test]
fn a_draft_has_the_strip_over_the_page_and_the_page_starts_under_it() {
    let rt = runtime(DRAFTED, 0);
    let page = rect_of(&rt, "page");
    let band = rect_of(&rt, "page-band");
    assert_eq!((band[0], band[1], band[2]), (page[0], page[1], page[2]), "across the pane's top");
    assert_eq!(rt.state.page_size.get(), Some((497, (660 - BAND) as u32)), "the page is shorter by the strip");

    let mut rt = runtime(DATED, 0);
    rt.frame(1.0 / 60.0);
    assert!(rt.presented("page-band").is_none(), "no strip on a published post");
    assert_eq!(rt.state.page_size.get(), Some((497, 660)));
}

#[test]
fn the_draft_switch_moves_the_strip_and_the_page_in_the_frame_it_is_pressed() {
    let (mut rt, _sent) = details_open(DATED);
    let row = rubric_app::look::row_key(rubric_app::post::PANEL, "draft");
    let press = |rt: &mut Runtime<State>| {
        settle(rt);
        let (x, y) = rt.find(&row).expect("the Draft row is drawn");
        rt.pointer_down(x, y);
        rt.frame(1.0 / 60.0);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
    };
    press(&mut rt);
    assert!(rt.presented("page-band").is_some(), "the strip is there in the press's frame");
    assert_eq!(rt.state.page_size.get(), Some((497, (660 - BAND) as u32)));
    press(&mut rt);
    assert!(rt.presented("page-band").is_none(), "and gone in the next press's frame");
    assert_eq!(rt.state.page_size.get(), Some((497, 660)));
}

#[test]
fn in_page_only_view_and_on_the_ground_the_page_stays_under_the_strip() {
    let mut rt = runtime(DRAFTED, 0);
    cmd_key(&mut rt, '3', false);
    settle_slide(&mut rt);
    assert!(rt.state.view_slide.get().is_none(), "the slide comes to rest under the strip");
    assert_eq!(rt.state.page_size.get(), Some((994, (660 - BAND) as u32)));
    assert_eq!(rect_of(&rt, "page-band")[2], 994.0, "the strip spans the pane");

    // Phone width: the sheet in its frame on the ground, the view still starting under the strip;
    // the strip keeps the pane's width and its own height.
    rt.update(|s, tx| {
        s.page_width = rubric_app::toolbar::PageWidth::Phone;
        rubric_app::state::apply_page_view(s, tx.scale());
    });
    rt.frame(1.0 / 60.0);
    let band = rect_of(&rt, "page-band");
    assert_eq!((band[2], band[3]), (994.0, rubric_app::band::HEIGHT));
    assert_eq!(rt.state.page_size.get(), Some((994, (660 - BAND) as u32)));
    assert_eq!(rt.state.page_frame_sent.get(), (rubric_app::toolbar::PHONE_WIDTH, 1.0), "the phone's sheet in the frame");
}

#[test]
fn the_draft_switch_during_a_slide_lands_the_page_under_the_strip() {
    let mut rt = runtime(DATED, 0);
    rt.key(KeyEvent { key: Key::Command('3'), mods: Mods { cmd: true, ..Mods::default() } });
    rt.frame(1.0 / 60.0);
    assert!(rt.state.view_slide.get().is_some(), "the panes are sliding");
    rt.update(|s, _| {
        assert!(s.post.front_matter_mut().unwrap().set_draft(true));
        rubric_app::state::details_changed_quiet(s);
    });
    settle_slide(&mut rt);
    assert!(rt.state.view_slide.get().is_none(), "nothing left sliding");
    assert_eq!(rt.state.page_size.get(), Some((994, (660 - BAND) as u32)));
}

// Sitting 12: the drafter's chooser.

const FIVE: [&str; 5] = ["low", "medium", "high", "xhigh", "max"];

/// A `rubric/drafter` answer as the server gives it: each model's steps with the models.
fn drafter_answer(models: &[&str], steps: impl Fn(&str) -> Vec<&'static str>, effort: Option<&str>) -> Value {
    let each: serde_json::Map<String, Value> = models.iter().map(|m| (m.to_string(), json!(steps(m)))).collect();
    json!({ "harness": "claude", "model": "opus", "effort": effort, "short": "opus, low", "models": models, "efforts": FIVE, "steps": each, "suggested": null })
}

/// The menu on `line` of `text` in a window of `size`, then its Draft row's note pressed and
/// the server's answers: the chooser is open on Claude Code's three models.
fn chooser_open_sized(text: &str, line: u32, size: (f32, f32), effort: Option<&str>) -> (Runtime<State>, std::sync::mpsc::Receiver<Value>) {
    let mut rt = runtime_sized(text, rubric_app::position::line_range(text, line).end, size);
    let (client, sent) = rubric_app::lsp::Client::recording();
    rubric_app::state::connected(&mut rt.state, client);
    rubric_app::state::moved(&mut rt.state);
    while sent.try_recv().is_ok() {}
    press(&mut rt, Key::Tab);
    let look = drafts(&sent);
    answer(&mut rt, &look[0], json!({ "words": "a tide clock", "drafter": "opus, low", "drafterNote": { "harness": "claude", "model": "opus", "effort": effort, "efforts": FIVE } }));
    press(&mut rt, Key::Right);
    for m in std::iter::from_fn(|| sent.try_recv().ok()).collect::<Vec<_>>() {
        match m["method"].as_str() {
            Some("rubric/harnesses") => answer(&mut rt, &m, json!([{ "name": "claude", "label": "Claude Code", "version": "2.1" }, { "name": "opencode", "label": "OpenCode", "version": "1.2" }])),
            Some("rubric/drafter") => answer(&mut rt, &m, drafter_answer(&["opus", "sonnet", "haiku"], |_| FIVE.to_vec(), effort)),
            _ => {}
        }
    }
    settle(&mut rt);
    assert!(chooser_of(&rt).is_some(), "the chooser is open");
    (rt, sent)
}

fn chooser_open(effort: Option<&str>) -> (Runtime<State>, std::sync::mpsc::Receiver<Value>) {
    chooser_open_sized(NEW, 1, (1000.0, 700.0), effort)
}

/// OpenCode looked at, and its forty models answered: twenty from each of two providers, the
/// one it offers first far down the list.
fn opencode_forty(rt: &mut Runtime<State>, sent: &std::sync::mpsc::Receiver<Value>) -> Vec<String> {
    click(rt, "drafter-tool-opencode");
    let forty: Vec<String> = (0..40).map(|i| if i % 2 == 0 { format!("openai/gpt-{i}") } else { format!("anthropic/claude-{i}") }).collect();
    let names: Vec<&str> = forty.iter().map(String::as_str).collect();
    let asked = sent_to(sent, "rubric/drafter");
    let mut body = drafter_answer(&names, |m| if m.starts_with("openai") { vec!["none", "low", "high", "xhigh"] } else { vec!["high", "max"] }, None);
    body["suggested"] = json!("anthropic/claude-33");
    answer(rt, asked.last().unwrap(), body);
    settle(rt);
    forty
}

#[test]
fn a_press_on_a_model_and_a_bar_chooses_them_for_the_line_and_the_row_shows_them() {
    let (mut rt, sent) = chooser_open(Some("low"));
    click(&mut rt, "drafter-model-claude-haiku");
    assert_eq!(rt.state.choice.as_ref().map(|(_, c)| (c.model.as_deref(), c.effort.as_deref())), Some((Some("haiku"), Some("low"))));
    click(&mut rt, "drafter-bar-2");
    assert_eq!(rt.state.choice.as_ref().and_then(|(_, c)| c.effort.as_deref()), Some("high"));
    let note = rt.state.panels[0].rows.iter().find_map(|r| match r {
        rubric_app::panel::Row::Item(i) => i.note_of.clone(),
        _ => None,
    }).expect("the Draft row's note");
    assert_eq!((note.name.as_str(), note.bars), ("Haiku", Some(vec![true, true, true, false, false])));
    assert!(drafts(&sent).is_empty(), "choosing drafts nothing");
    // Back to the menu; Return drafts with what was chosen.
    click(&mut rt, "panel-back");
    assert_eq!(top(&rt).as_deref(), Some("draft"));
    press(&mut rt, Key::Enter);
    assert_eq!(drafts(&sent)[0]["params"]["drafter"], json!({ "harness": "claude", "model": "haiku", "effort": "high" }));
}

#[test]
fn a_press_on_a_tool_asks_for_its_models_and_no_step_of_the_last_tool_can_be_pressed_meanwhile() {
    let (mut rt, sent) = chooser_open(Some("medium"));
    let bar = rect_of(&rt, "drafter-bar-4");
    click(&mut rt, "drafter-tool-opencode");
    let asked = sent_to(&sent, "rubric/drafter");
    assert_eq!(asked.last().unwrap()["params"]["harness"], "opencode");
    assert!(chooser_of(&rt).unwrap().meter().is_none(), "no meter while its models load");
    assert!(!rt.elements().iter().any(|e| e.key.as_deref().is_some_and(|k| k.starts_with("drafter-bar-"))));
    rt.pointer_down(bar[0] + bar[2] / 2.0, bar[1] + bar[3] / 2.0);
    rt.pointer_up(bar[0] + bar[2] / 2.0, bar[1] + bar[3] / 2.0);
    rt.frame(1.0 / 60.0);
    assert_ne!(rt.state.choice.as_ref().and_then(|(_, c)| c.effort.as_deref()), Some("max"), "the press where Claude's top step was chose nothing");
    // Its answer; its model pressed: that model's own steps.
    answer(&mut rt, asked.last().unwrap(), drafter_answer(&["openai/gpt-6"], |_| vec!["none", "low", "high", "xhigh"], None));
    settle(&mut rt);
    click(&mut rt, "drafter-model-opencode-openai/gpt-6");
    settle(&mut rt);
    let c = chooser_of(&rt).unwrap();
    assert_eq!((c.model.as_deref(), c.steps.as_ref().map(Vec::len)), (Some("openai/gpt-6"), Some(4)));
    assert_eq!(rt.find("drafter-bar-4"), None, "four bars, not five");
}

#[test]
fn a_typed_filter_narrows_the_models_that_can_be_pressed() {
    let (mut rt, sent) = chooser_open(Some("low"));
    let forty = opencode_forty(&mut rt, &sent);
    assert!(rt.find("drafter-filter").is_some(), "forty do not fit: a filter");
    // Its list came after the press: open at its top with the keys on its first row, not at the
    // model it offers first.
    let c = chooser_of(&rt).unwrap();
    assert_eq!((c.first.as_deref(), c.nav.model_at), (Some("openai/gpt-0"), 0));
    let (list, row) = (rect_of(&rt, "drafter-models-scroll"), rect_of(&rt, "drafter-model-opencode-openai/gpt-0"));
    assert!(row[1] >= list[1] && row[1] + row[3] <= list[1] + list[3], "{row:?} outside {list:?}");
    for ch in "claude-1".chars() {
        press(&mut rt, Key::Text(ch.to_string()));
    }
    settle(&mut rt);
    let rows = model_rows(&rt);
    let want: Vec<String> = forty.iter().filter(|m| m.contains("claude-1")).map(|m| format!("drafter-model-opencode-{m}")).collect();
    assert_eq!(rows.len(), want.len(), "{rows:?}");
    assert!(rows.iter().all(|r| want.contains(r)), "{rows:?}");
    assert_eq!(rt.state.edit.text, NEW, "the typing went to the filter, not the writing");
    // Return chooses the lit match, the first.
    press(&mut rt, Key::Enter);
    let first = forty.iter().find(|m| m.contains("claude-1")).unwrap();
    assert_eq!(rt.state.choice.as_ref().and_then(|(_, c)| c.model.clone()).as_ref(), Some(first));
    // A filter that matches nothing leaves nothing to press.
    for ch in "zz".chars() {
        press(&mut rt, Key::Text(ch.to_string()));
    }
    settle(&mut rt);
    assert!(model_rows(&rt).is_empty());
    assert!(rt.find("drafter-models-none").is_some());
}

#[test]
fn the_chooser_is_inside_the_window_at_the_top_middle_and_foot_of_the_writing_and_opens_upward_at_the_foot() {
    let mut upward = 0;
    for before in [0usize, 7, 14] {
        let text = format!("{}::: new: a tide clock\n:::\n{}", "A line of writing.\n\n".repeat(before), "After.\n\n".repeat(30));
        let line = (before * 2) as u32;
        let (rt, _sent) = chooser_open_sized(&text, line, (1000.0, 700.0), Some("low"));
        let r = rect_of(&rt, "panel-1");
        assert!(r[0] >= 0.0 && r[1] >= rubric_app::TITLE && r[0] + r[2] <= 1000.0 && r[1] + r[3] <= 700.0, "{before}: {r:?}");
        let at = rect_of(&rt, "panel-anchor");
        if r[1] < at[1] {
            assert!(r[1] + r[3] <= at[1], "{before}: above, it ends above its line: {r:?} {at:?}");
            upward += 1;
        } else {
            assert!(r[1] >= at[1] + at[3], "{before}: under its line: {r:?} {at:?}");
        }
    }
    assert!(upward >= 1, "near the window's foot it opens upward");
}

#[test]
fn in_a_narrow_pane_the_tools_are_a_row_of_marks_above_the_models() {
    let (rt, _sent) = chooser_open_sized(NEW, 1, (760.0, 700.0), Some("low"));
    assert!(chooser_of(&rt).unwrap().narrow);
    let r = rect_of(&rt, "panel-1");
    assert!(r[0] + r[2] <= rt.state.pane[0] + rt.state.pane[2], "inside the writing pane: {r:?} {:?}", rt.state.pane);
    let claude = rect_of(&rt, "drafter-tool-claude");
    let opencode = rect_of(&rt, "drafter-tool-opencode");
    assert_eq!(claude[1], opencode[1], "one row");
    let opus = rect_of(&rt, "drafter-model-claude-opus");
    assert!(opus[1] > claude[1] + claude[3], "the models under the marks");
}

/// The bars under the narrow row's marks, by key.
fn tool_bars(rt: &Runtime<State>) -> Vec<String> {
    rt.elements().into_iter().filter(|e| !e.exiting).filter_map(|e| e.key).filter(|k| k.starts_with("drafter-tool-bar-")).collect()
}

#[test]
fn in_the_row_of_marks_only_the_chosen_tool_has_the_bar_and_looking_does_not_move_it() {
    let (mut rt, sent) = chooser_open_sized(NEW, 1, (760.0, 700.0), Some("low"));
    assert!(chooser_of(&rt).unwrap().narrow);
    assert_eq!(tool_bars(&rt), ["drafter-tool-bar-claude"]);
    let (mark, bar) = (rect_of(&rt, "drafter-tool-claude"), rect_of(&rt, "drafter-tool-bar-claude"));
    assert!(bar[0] >= mark[0] && bar[0] + bar[2] <= mark[0] + mark[2] && bar[1] > mark[1] + mark[3] / 2.0, "under its mark: {bar:?} {mark:?}");
    // OpenCode looked at: the bar stays on the chosen tool.
    look_at_opencode(&mut rt, &sent, &["openai/gpt-6"], &["low"], "low");
    assert_eq!(tool_bars(&rt), ["drafter-tool-bar-claude"]);
    // One of its models chosen: the bar moves with the choice.
    click(&mut rt, "drafter-model-opencode-openai/gpt-6");
    settle(&mut rt);
    assert_eq!(tool_bars(&rt), ["drafter-tool-bar-opencode"]);
}

#[test]
fn a_drafter_with_no_effort_set_has_no_meter_on_its_row_and_none_lit_in_the_chooser() {
    let (rt, _sent) = chooser_open(None);
    let c = chooser_of(&rt).unwrap();
    assert_eq!(c.meter(), Some(vec![false; 5]), "the model's five steps, none lit");
    assert!(rt.find("drafter-bar-0").is_some());
    let note = rt.state.panels[0].rows.iter().find_map(|r| match r {
        rubric_app::panel::Row::Item(i) => i.note_of.clone(),
        _ => None,
    }).unwrap();
    assert_eq!(note.bars, None, "no meter on the row: its level is the tool's to say");
}

#[test]
fn the_stand_in_shows_its_flask_and_test_and_no_meter() {
    let (rt, _sent) = with_menu(NEW, 1, json!({ "words": "a tide clock", "drafter": "Test", "drafterNote": { "standIn": true } }));
    let note = rt.state.panels[0].rows.iter().find_map(|r| match r {
        rubric_app::panel::Row::Item(i) => i.note_of.clone(),
        _ => None,
    }).unwrap();
    assert_eq!((note.mark, note.bars), (rubric_app::draft::NoteMark::StandIn, None));
    assert!(rt.find("chip-meter-0-0").is_none());
}

#[test]
fn settings_draws_the_same_chooser_and_a_press_on_a_model_or_a_bar_sets_the_drafter() {
    let cfg = config("s12-settings-chooser");
    let mut rt = settings_runtime(&cfg, false);
    open_drafting(&mut rt);
    let set = std::rc::Rc::new(std::cell::RefCell::new(Vec::<(Option<String>, Option<String>)>::new()));
    let seen = set.clone();
    rt.update(move |s, tx| {
        let mut snap = rubric_app::state::settings_snapshot(&State::open(PathBuf::from("/nonexistent/p.md"), String::new()));
        snap.config_dir = s.config_dir.clone();
        snap.has_server = true;
        snap.tools = rubric_app::draft::Tool::list(&json!([{ "name": "claude", "label": "Claude Code", "version": "2.1" }, { "name": "opencode", "label": "OpenCode", "version": null }]));
        snap.harness = "claude".into();
        snap.model = Some("opus".into());
        snap.effort = Some("low".into());
        snap.models = vec!["opus".into(), "sonnet".into(), "haiku".into()];
        let steps = snap.models.iter().map(|m| (m.clone(), FIVE.map(String::from).to_vec())).collect();
        snap.models_by_tool.insert("claude".into(), rubric_app::draft::Kept { models: snap.models.clone(), steps, ..Default::default() });
        s.apply_snapshot(snap, tx);
        s.on_set_drafter = Some(Box::new(move |_, m, e| seen.borrow_mut().push((m, e))));
        s.on_drafter_query = Some(Box::new(|_, _| {}));
    });
    settle_any(&mut rt);
    let chooser = rect_in(&rt, "settings-chooser");
    assert!(chooser[1] + chooser[3] <= rubric_app::settings::WINDOW_HEIGHT, "inside Settings' one size: {chooser:?}");
    assert!(rt.find("settings-filter").is_none(), "three fit: no filter");
    click_settings(&mut rt, "settings-bar-3");
    click_settings(&mut rt, "settings-model-claude-sonnet");
    assert_eq!(set.borrow().as_slice(), [(Some("opus".into()), Some("xhigh".into())), (Some("sonnet".into()), Some("xhigh".into()))]);
    // OpenCode is not installed: a press on it chooses nothing.
    click_settings(&mut rt, "settings-tool-opencode");
    assert_eq!(rt.state.harness, "claude");
    std::fs::remove_dir_all(&cfg).unwrap();
}

#[test]
fn left_from_the_tools_goes_back_to_the_menu_and_leaves_the_caret() {
    let (mut rt, _sent) = chooser_open(Some("low"));
    let caret = rt.state.edit.focus;
    press(&mut rt, Key::Left);
    assert_eq!(chooser_of(&rt).unwrap().nav.zone, rubric_app::chooser::Zone::Tools);
    press(&mut rt, Key::Left);
    assert_eq!(top(&rt).as_deref(), Some("draft"), "back to the menu");
    assert_eq!(rt.state.edit.focus, caret, "the caret did not move");
}

#[test]
fn the_first_letter_typed_after_the_chooser_reopens_reaches_its_filter() {
    let (mut rt, sent) = chooser_open(Some("low"));
    opencode_forty(&mut rt, &sent);
    // Its list opens at the top: a model in view there.
    click(&mut rt, "drafter-model-opencode-anthropic/claude-3");
    press(&mut rt, Key::Text("g".into()));
    settle(&mut rt);
    click(&mut rt, "panel-back");
    press(&mut rt, Key::Right);
    for m in std::iter::from_fn(|| sent.try_recv().ok()).collect::<Vec<_>>() {
        if m["method"] == "rubric/harnesses" {
            answer(&mut rt, &m, json!([{ "name": "claude", "version": "2.1" }, { "name": "opencode", "version": "1.2" }]));
        }
    }
    settle(&mut rt);
    assert!(rt.find("drafter-filter").is_some(), "OpenCode's list again, with its filter");
    press(&mut rt, Key::Text("p".into()));
    assert_eq!(rt.state.chooser_filter.text, "p");
}

#[test]
fn settings_opens_with_the_keys_on_the_chosen_tool_and_return_leaves_it() {
    let cfg = config("s12-settings-start");
    let mut rt = settings_runtime(&cfg, false);
    open_drafting(&mut rt);
    rt.update(|s, tx| {
        let mut snap = rubric_app::state::settings_snapshot(&State::open(PathBuf::from("/nonexistent/p.md"), String::new()));
        snap.config_dir = s.config_dir.clone();
        snap.has_server = true;
        snap.tools = rubric_app::draft::Tool::list(&json!([{ "name": "claude", "version": "2.1" }, { "name": "opencode", "version": "1.2" }]));
        snap.harness = "opencode".into();
        snap.model = Some("openai/gpt-6".into());
        snap.models = vec!["openai/gpt-6".into(), "openai/gpt-6-fast".into()];
        snap.models_by_tool.insert("opencode".into(), rubric_app::draft::Kept { models: snap.models.clone(), ..Default::default() });
        s.apply_snapshot(snap, tx);
        s.on_set_drafter = Some(Box::new(|_, _, _| {}));
        s.on_drafter_query = Some(Box::new(|_, _| {}));
    });
    settle_any(&mut rt);
    let p = rt.state.look.palette;
    let fill = |rt: &Runtime<rubric_app::settings::SettingsState>, k: &str| rt.elements().into_iter().find(|e| e.key.as_deref() == Some(k)).unwrap().fill;
    assert_eq!(fill(&rt, "settings-tool-opencode"), p.hover);
    assert_ne!(fill(&rt, "settings-tool-claude"), p.hover, "only the chosen tool is shaded");
    rt.key(KeyEvent { key: Key::Enter, mods: Mods::default() });
    rt.frame(1.0 / 60.0);
    assert_eq!((rt.state.harness.as_str(), rt.state.model.as_deref()), ("opencode", Some("openai/gpt-6")));
    std::fs::remove_dir_all(&cfg).unwrap();
}

// Sitting 13: looking is not choosing, the Draft row's note, the bars' press area.

/// The Draft row's note at the caret's menu.
fn draft_note(rt: &Runtime<State>) -> rubric_app::draft::Note {
    rt.state.panels[0].rows.iter().find_map(|r| match r {
        rubric_app::panel::Row::Item(i) => i.note_of.clone(),
        _ => None,
    }).expect("the Draft row's note")
}

/// OpenCode looked at in the chooser at the caret, and its models answered with `steps` each.
/// The answer names the writer's default with `effort`, as every `rubric/drafter` answer does.
fn look_at_opencode(rt: &mut Runtime<State>, sent: &std::sync::mpsc::Receiver<Value>, models: &[&str], steps: &[&'static str], effort: &str) {
    click(rt, "drafter-tool-opencode");
    let asked = sent_to(sent, "rubric/drafter");
    let steps = steps.to_vec();
    answer(rt, asked.last().expect("its models asked for"), drafter_answer(models, |_| steps.clone(), Some(effort)));
    settle(rt);
}

/// The elements keyed `key`, not leaving.
fn all_keyed<S: 'static>(rt: &Runtime<S>, key: &str) -> Vec<[f32; 4]> {
    rt.elements().into_iter().filter(|e| !e.exiting && e.key.as_deref() == Some(key)).map(|e| e.rect).collect()
}

fn inside(a: [f32; 4], b: [f32; 4]) -> bool {
    a[0] >= b[0] && a[1] >= b[1] && a[0] + a[2] <= b[0] + b[2] && a[1] + a[3] <= b[1] + b[3]
}

#[test]
fn a_tool_looked_at_at_the_caret_chooses_nothing_and_the_chooser_opens_again_on_the_chosen_tool() {
    let (mut rt, sent) = chooser_open(Some("low"));
    let before = draft_note(&rt);
    look_at_opencode(&mut rt, &sent, &["openai/gpt-6", "openai/gpt-6-fast"], &["none", "low", "high"], "low");
    assert!(rt.state.choice.is_none(), "looking chooses nothing for the line");
    assert_eq!(draft_note(&rt), before, "the Draft row is as it was");
    assert!(model_rows(&rt).contains(&"drafter-model-opencode-openai/gpt-6".to_string()), "its models shown");
    // Exactly one tool marked chosen, Claude Code; the one looked at shaded; nothing ticked or
    // metered under it.
    let checks = all_keyed(&rt, "drafter-tool-check");
    assert_eq!(checks.len(), 1, "{checks:?}");
    assert!(inside(checks[0], rect_of(&rt, "drafter-tool-claude")));
    let p = rt.state.look.palette;
    let fill = |k: &str| rt.elements().into_iter().find(|e| e.key.as_deref() == Some(k)).unwrap().fill;
    assert_eq!(fill("drafter-tool-opencode"), p.hover);
    assert_ne!(fill("drafter-tool-claude"), p.hover);
    assert!(rt.find("drafter-model-check").is_none());
    assert!(rt.find("drafter-bar-0").is_none());

    // Back to the menu and in again: the chosen tool shown.
    press(&mut rt, Key::Escape);
    assert_eq!(top(&rt).as_deref(), Some("draft"));
    press(&mut rt, Key::Right);
    for m in std::iter::from_fn(|| sent.try_recv().ok()).collect::<Vec<_>>() {
        match m["method"].as_str() {
            Some("rubric/harnesses") => answer(&mut rt, &m, json!([{ "name": "claude", "version": "2.1" }, { "name": "opencode", "version": "1.2" }])),
            Some("rubric/drafter") => answer(&mut rt, &m, drafter_answer(&["opus", "sonnet", "haiku"], |_| FIVE.to_vec(), Some("low"))),
            _ => {}
        }
    }
    settle(&mut rt);
    assert_eq!(chooser_of(&rt).map(|c| c.shown().to_string()).as_deref(), Some("claude"));
    assert!(model_rows(&rt).contains(&"drafter-model-claude-opus".to_string()));
    assert!(rt.find("drafter-model-check").is_some(), "its model ticked");
}

#[test]
fn a_model_pressed_in_a_tool_looked_at_chooses_tool_model_and_the_nearest_effort_and_is_where_its_keys_start() {
    let (mut rt, sent) = chooser_open(Some("xhigh"));
    // OpenCode's models were not kept when it was pressed; its models stop at high.
    look_at_opencode(&mut rt, &sent, &["openai/gpt-6", "openai/gpt-6-fast"], &["none", "low", "high"], "xhigh");
    click(&mut rt, "drafter-model-opencode-openai/gpt-6-fast");
    let chosen = rt.state.choice.as_ref().map(|(_, c)| c.clone()).unwrap();
    assert_eq!((chosen.harness.as_str(), chosen.model.as_deref(), chosen.effort.as_deref()), ("opencode", Some("openai/gpt-6-fast"), Some("high")), "the held xhigh's nearest");
    let note = draft_note(&rt);
    assert_eq!((note.name.as_str(), note.bars), ("gpt-6-fast", Some(vec![true, true, true])));

    // Claude Code chosen again, then OpenCode looked at: the keys start on its first row, not on
    // the model last chosen there.
    click(&mut rt, "drafter-tool-claude");
    click(&mut rt, "drafter-model-claude-sonnet");
    click(&mut rt, "drafter-tool-opencode");
    let c = chooser_of(&rt).unwrap();
    assert_eq!(c.first.as_deref(), Some("openai/gpt-6"));
    assert_eq!(c.filtered()[c.nav.model_at].as_str(), "openai/gpt-6");
    assert!(sent_to(&sent, "rubric/drafter").is_empty(), "kept: nothing asked");
    press(&mut rt, Key::Escape);
    press(&mut rt, Key::Enter);
    assert_eq!(drafts(&sent)[0]["params"]["drafter"], json!({ "harness": "claude", "model": "sonnet", "effort": "high" }));
}

#[test]
fn the_chooser_shows_the_lines_own_choice_and_never_the_defaults_effort_under_it() {
    let (mut rt, sent) = chooser_open(Some("low"));
    press(&mut rt, Key::Escape);
    rt.update(|s, _| {
        s.choice = Some(("::: new: a tide clock".into(), rubric_app::draft::Choice { harness: "claude".into(), model: Some("sonnet".into()), effort: None }));
    });
    press(&mut rt, Key::Right);
    for m in std::iter::from_fn(|| sent.try_recv().ok()).collect::<Vec<_>>() {
        match m["method"].as_str() {
            Some("rubric/harnesses") => answer(&mut rt, &m, json!([{ "name": "claude", "version": "2.1" }, { "name": "opencode", "version": "1.2" }])),
            Some("rubric/drafter") => answer(&mut rt, &m, drafter_answer(&["opus", "sonnet", "haiku"], |_| FIVE.to_vec(), Some("low"))),
            _ => {}
        }
    }
    settle(&mut rt);
    let c = chooser_of(&rt).unwrap();
    assert_eq!((c.model.as_deref(), c.effort.as_deref()), (Some("sonnet"), None));
    assert_eq!(c.meter(), Some(vec![false; 5]), "none lit: the line drafts at the tool's default");
}

#[test]
fn each_bar_takes_a_press_across_sixteen_points_and_the_rows_height() {
    let (mut rt, _sent) = chooser_open(Some("low"));
    let row = rect_of(&rt, "drafter-effort");
    let bar = rect_of(&rt, "drafter-bar-3");
    assert!(bar[2] >= 16.0 && bar[3] >= row[3] - 0.5, "{bar:?} in {row:?}");
    // A press near its edge and its foot chooses it.
    let (x, y) = (bar[0] + bar[2] - 1.5, bar[1] + bar[3] - 1.5);
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.choice.as_ref().and_then(|(_, c)| c.effort.as_deref()), Some("xhigh"));
}

#[test]
fn a_long_model_name_is_whole_on_the_draft_row() {
    let name = "gpt-6.1-sol-codex-preview-01";
    assert_eq!(name.len(), 28);
    let (rt, _sent) = with_menu(NEW, 1, json!({ "words": "a tide clock", "drafter": "x", "drafterNote": { "harness": "opencode", "model": format!("openai/{name}"), "effort": "low", "efforts": ["none", "low", "high", "xhigh"] } }));
    assert_eq!(draft_note(&rt).name, name);
    let shown = rect_of(&rt, "chip-name-0-0");
    let whole = rubric_app::draft::ui_width(name, 11.5);
    assert!(shown[2] >= whole - 0.5, "cut: {} of {whole}", shown[2]);
    let panel = rect_of(&rt, "panel-0");
    assert!(panel[2] <= rubric_app::chooser::WIDTH + 0.5, "{panel:?}");
}

#[test]
fn in_settings_a_tool_looked_at_sends_and_saves_nothing_and_a_model_there_chooses_both() {
    let cfg = config("s13-looking");
    rubric_app::settings::save_drafter(&cfg, &rubric_app::settings::SavedDrafter { harness: "claude".into(), model: Some("opus".into()), effort: Some("xhigh".into()) }).unwrap();
    let saved = std::fs::read(cfg.join("app.json")).unwrap();
    let mut rt = settings_runtime(&cfg, false);
    open_drafting(&mut rt);
    type Sets = std::rc::Rc<std::cell::RefCell<Vec<(String, Option<String>, Option<String>)>>>;
    let set: Sets = Default::default();
    let asked = std::rc::Rc::new(std::cell::RefCell::new(Vec::<String>::new()));
    let (st, ak) = (set.clone(), asked.clone());
    rt.update(move |s, tx| {
        let mut snap = rubric_app::state::settings_snapshot(&State::open(PathBuf::from("/nonexistent/p.md"), String::new()));
        snap.config_dir = s.config_dir.clone();
        snap.has_server = true;
        snap.tools = rubric_app::draft::Tool::list(&json!([{ "name": "claude", "version": "2.1" }, { "name": "opencode", "version": "1.2" }]));
        snap.harness = "claude".into();
        snap.model = Some("opus".into());
        snap.effort = Some("xhigh".into());
        snap.models = vec!["opus".into(), "sonnet".into()];
        let five: Vec<String> = FIVE.map(String::from).to_vec();
        snap.models_by_tool.insert("claude".into(), rubric_app::draft::Kept { models: snap.models.clone(), steps: snap.models.iter().map(|m| (m.clone(), five.clone())).collect(), ..Default::default() });
        let oc: Vec<String> = vec!["openai/gpt-6".into(), "openai/gpt-6-fast".into()];
        let three: Vec<String> = ["none", "low", "high"].map(String::from).to_vec();
        snap.models_by_tool.insert("opencode".into(), rubric_app::draft::Kept { steps: oc.iter().map(|m| (m.clone(), three.clone())).collect(), models: oc, ..Default::default() });
        s.apply_snapshot(snap, tx);
        s.on_set_drafter = Some(Box::new(move |h, m, e| st.borrow_mut().push((h, m, e))));
        s.on_drafter_query = Some(Box::new(move |h, _| ak.borrow_mut().push(h)));
        s.on_tool_models = Some(Box::new(|_| {}));
    });
    settle_any(&mut rt);

    click_settings(&mut rt, "settings-tool-opencode");
    assert!(set.borrow().is_empty() && asked.borrow().is_empty(), "nothing sent: {:?} {:?}", set.borrow(), asked.borrow());
    assert_eq!(std::fs::read(cfg.join("app.json")).unwrap(), saved, "app.json as it was");
    assert_eq!((rt.state.harness.as_str(), rt.state.model.as_deref(), rt.state.effort.as_deref()), ("claude", Some("opus"), Some("xhigh")));
    let checks = all_keyed(&rt, "settings-tool-check");
    assert_eq!(checks.len(), 1, "one tool marked chosen");
    assert!(inside(checks[0], rect_in(&rt, "settings-tool-claude")));
    assert!(rt.find("settings-model-check").is_none() && rt.find("settings-bar-0").is_none());

    // Back on Claude Code: its model ticked, its effort as before.
    click_settings(&mut rt, "settings-tool-claude");
    let tick = all_keyed(&rt, "settings-model-check");
    assert_eq!(tick.len(), 1);
    assert!(inside(tick[0], rect_in(&rt, &rubric_app::chooser::model_key("settings", "claude", "opus"))));
    assert_eq!(rt.state.chooser().meter(), Some(vec![true, true, true, true, false]), "xhigh");

    // A model in OpenCode: tool, model and the nearest effort, in one choice.
    click_settings(&mut rt, "settings-tool-opencode");
    click_settings(&mut rt, &rubric_app::chooser::model_key("settings", "opencode", "openai/gpt-6-fast"));
    assert_eq!(set.borrow().as_slice(), [("opencode".to_string(), Some("openai/gpt-6-fast".to_string()), Some("high".to_string()))]);
    assert_eq!(rubric_app::settings::load_app_settings(&cfg).drafter.map(|d| d.harness).as_deref(), Some("opencode"));

    // Claude Code looked at, Settings closed and opened: the chosen tool shown.
    click_settings(&mut rt, "settings-tool-claude");
    rt.update(|s, _| s.on_closed());
    assert_eq!(rt.state.chooser().shown(), "opencode");
    std::fs::remove_dir_all(&cfg).unwrap();
}

#[test]
fn in_settings_a_tool_looked_at_whose_models_fail_shows_why_not_loading() {
    let dir = config("s13-tool-error");
    let (mut rt, sent) = s8_connected_rt("Hello.\n");
    while sent.try_recv().is_ok() {}
    rt.update(|s, _| rubric_app::state::load_tool_models(s, "opencode".into()));
    let asked = sent.try_recv().expect("its models asked for");
    assert_eq!((asked["method"].as_str(), asked["params"]["harness"].as_str()), (Some("rubric/drafter"), Some("opencode")));
    let id = asked["id"].as_i64().unwrap();
    rt.update(move |s, _| {
        rubric_app::state::incoming(s, Incoming::Response { id, result: Ok(json!({ "harness": "claude", "models": [], "error": "opencode is not signed in" })) });
    });
    let mut srt = settings_runtime(&dir, false);
    open_drafting(&mut srt);
    let mut snap = rubric_app::state::settings_snapshot(&rt.state);
    snap.has_server = true;
    snap.tools = rubric_app::draft::Tool::list(&json!([{ "name": "claude", "version": "2.1" }, { "name": "opencode", "version": "1.2" }]));
    srt.update(move |s, tx| {
        s.on_tool_models = Some(Box::new(|_| {}));
        s.apply_snapshot(snap, tx);
    });
    settle_any(&mut srt);
    click_settings(&mut srt, "settings-tool-opencode");
    settle_any(&mut srt);
    assert!(srt.find("settings-models-loading").is_none(), "not Loading");
    assert!(srt.find("settings-models-none").is_some(), "its reason in the models' place");
    assert!(srt.state.chooser().empty.is_some());
    let _ = std::fs::remove_dir_all(&dir);
}


/// A post long enough to scroll, with front matter: paragraph `i` starts on the file's line
/// `4 + 2 * i`.
fn long_post() -> String {
    let mut body = String::new();
    for i in 0..80 {
        body.push_str(&format!("Paragraph {i} along the coast path with enough words to fill a full line.\n\n"));
    }
    format!("---\ntitle: Long walk\n---\n\n{body}")
}

fn clicked(rt: &mut Runtime<State>, uri: &str, line: u32) {
    tell(rt, Incoming::Notification { method: "rubric/clicked".into(), params: json!({ "uri": uri, "line": line }) });
    rt.frame(1.0 / 60.0);
}

/// The caret's line on screen lies inside the writing's viewport.
fn caret_in_view(rt: &Runtime<State>) -> bool {
    let view = rect_of(rt, "writing");
    let line = rt.text_line("editor", rt.state.edit.range().1).expect("caret line");
    line.rect[1] >= view[1] && line.rect[1] + line.rect[3] <= view[1] + view[3]
}

#[test]
fn a_click_in_the_page_puts_the_caret_at_the_blocks_line_and_shows_it_without_touching_the_text() {
    let text = long_post();
    let (mut rt, sent) = on_line(&text, 0);
    settle(&mut rt);
    let uri = rt.state.uri.clone();
    let before = (rt.state.edit.text.clone(), rt.state.version);
    rt.state.page_has_keys = true;

    clicked(&mut rt, &uri, 4 + 2 * 60);
    settle(&mut rt);
    let at = rt.state.edit.text.find("Paragraph 60").unwrap();
    assert_eq!(rt.state.edit.range(), (at, at), "the caret is at the start of the block's line");
    assert!(caret_in_view(&rt), "the writing scrolled to the line");
    assert!(editor_focused(&rt));
    assert!(!rt.state.page_has_keys, "the keys come back to the writing");
    assert_eq!((rt.state.edit.text.clone(), rt.state.version), before, "the text is not changed");
    let cursor: Vec<Value> = std::iter::from_fn(|| sent.try_recv().ok()).filter(|m| m["method"] == "rubric/cursor").collect();
    assert_eq!(cursor.last().map(|m| m["params"]["line"].clone()), Some(json!(4 + 2 * 60)), "the page is told the file's line");
}

#[test]
fn a_click_on_a_line_already_in_view_moves_the_caret_and_not_the_writing() {
    let text = long_post();
    let (mut rt, _sent) = on_line(&text, 0);
    settle(&mut rt);
    let uri = rt.state.uri.clone();
    let body_top = rect_of(&rt, "writing-body")[1];

    clicked(&mut rt, &uri, 4 + 2 * 3);
    settle(&mut rt);
    let at = rt.state.edit.text.find("Paragraph 3 ").unwrap();
    assert_eq!(rt.state.edit.range(), (at, at));
    assert_eq!(rect_of(&rt, "writing-body")[1], body_top, "nothing scrolled");
}

#[test]
fn a_click_past_the_end_in_the_front_matter_or_for_another_post_is_ignored() {
    let text = long_post();
    let (mut rt, _sent) = on_line(&text, 0);
    settle(&mut rt);
    let uri = rt.state.uri.clone();
    let caret = rt.state.edit.range();
    let lines = text.split('\n').count() as u32;

    for (u, line) in [(uri.as_str(), lines), (uri.as_str(), 1), ("file:///other.md", 4 + 2 * 60)] {
        clicked(&mut rt, u, line);
        assert_eq!(rt.state.edit.range(), caret, "{u} line {line} moves nothing");
    }
    // The text's last line is a line like any other.
    clicked(&mut rt, &uri, lines - 1);
    assert_eq!(rt.state.edit.range().1, rt.state.edit.text.len());
}

#[test]
fn a_click_in_the_page_closes_an_open_menu_first() {
    let text = "::: quote\nWords inside.\n:::\n\nAfter.\n";
    let (mut rt, _sent) = part_menu(text, 0, quote("catalog"), json!({ "words": "A quote", "of": "quote", "catalog": true }));
    settle(&mut rt);
    assert!(!rt.state.panels.is_empty(), "a menu is open");
    let uri = rt.state.uri.clone();

    clicked(&mut rt, &uri, 4);
    settle(&mut rt);
    assert!(rt.state.panels.is_empty());
    assert_eq!(rt.state.edit.range(), (text.find("After").unwrap(), text.find("After").unwrap()));
}

// Sitting 17.

/// Settings asks `rubric/drafter`, the writer chooses before it answers, and the answer to
/// `rubric/setDrafter` comes first: the older answer leaves the choice, the effort and the
/// drafter's name as chosen, and only its models are kept.
#[test]
fn a_drafter_answer_asked_before_a_choice_leaves_the_choice_as_made() {
    for (model, effort) in [("sonnet", Some("xhigh")), ("haiku", None)] {
        let mut rt = runtime("text", 0);
        rt.state.settings_drafter = rubric_app::settings::SavedDrafter { harness: "claude".into(), model: Some("opus".into()), effort: Some("medium".into()) };
        let (client, sent) = rubric_app::lsp::Client::recording();
        rubric_app::state::connected(&mut rt.state, client);
        while sent.try_recv().is_ok() {}
        rubric_app::state::open_settings(&mut rt.state);
        let asked = std::iter::from_fn(|| sent.try_recv().ok()).find(|m| m["method"] == "rubric/drafter").expect("rubric/drafter");
        rubric_app::state::apply_settings_drafter(&mut rt.state, "claude".into(), Some(model.into()), effort.map(String::from));
        let set = std::iter::from_fn(|| sent.try_recv().ok()).find(|m| m["method"] == "rubric/setDrafter").expect("rubric/setDrafter");
        let short = format!("{model}, {}", effort.unwrap_or("default"));
        answer(&mut rt, &set, json!({ "short": short, "tool": "Claude Code" }));
        // Asked about Opus before the choice: Opus's three steps, the server's old effort.
        answer(&mut rt, &asked, json!({ "harness": "claude", "model": "opus", "effort": "medium", "short": "opus, medium", "models": ["opus", "sonnet", "haiku"], "efforts": ["low", "medium", "high"] }));
        let d = &rt.state.settings_drafter;
        assert_eq!((d.model.as_deref(), d.effort.as_deref()), (Some(model), effort), "the choice as made");
        assert_eq!(rt.state.drafter.as_deref(), Some(short.as_str()), "the drafter's name from the choice");
        assert_eq!(rt.state.tool_models.get("claude").map(|k| k.models.len()), Some(3), "its models kept");
    }
}

/// The drawer closed over the writing slides out whole: drawn at full opacity on every frame it
/// is drawn, further left each frame, and gone once the slide is over.
#[test]
fn the_drawer_leaves_by_sliding_out_whole_and_then_is_gone() {
    let (mut rt, dir, _) = drawer_open("s17-leave");
    rt.key(KeyEvent { key: Key::Escape, mods: Mods::default() });
    let mut xs = Vec::new();
    for _ in 0..30 {
        rt.frame(1.0 / 60.0);
        if let Some((rect, opacity)) = rt.presented("drawer") {
            assert_eq!(opacity, 1.0, "drawn whole while it slides");
            xs.push(rect[0]);
        }
    }
    assert!(!rt.state.drawer.open);
    assert!(xs.len() >= 4, "drawn through the slide: {xs:?}");
    assert!(xs.windows(2).all(|w| w[1] <= w[0]) && xs[xs.len() - 1] < xs[0], "slides left: {xs:?}");
    assert!(rt.presented("drawer").is_none(), "gone once the slide is over");
    let _ = std::fs::remove_dir_all(dir);
}

/// With the drawer open, a press in the page closes it and goes no further: the page neither
/// takes the keys nor the press.
#[test]
fn a_press_in_the_page_closes_the_drawer_and_does_nothing_else() {
    let (mut rt, dir, _) = drawer_open("s17-page-press");
    assert!(rubric_app::state::covered(&rt.state), "the page's press is the drawer's");
    let caret = rt.state.edit.focus;
    rt.update(|s, tx| rubric_app::state::page_pressed_covered(s, tx));
    settle(&mut rt);
    assert!(!rt.state.drawer.open && !rt.state.page_has_keys);
    assert_eq!(rt.state.edit.focus, caret);
    assert!(!rubric_app::state::covered(&rt.state), "the next press is the page's");
    let _ = std::fs::remove_dir_all(dir);
}

/// A right-click on the menu's own line, or where there is no line, only closes the menu.
#[test]
fn a_right_click_on_the_menus_own_line_or_off_the_writing_only_closes_it() {
    let text = "first\n\nsecond\n\nlast";
    let (mut rt, sent) = on_line(text, 0);
    right_click_line(&mut rt, 3);
    assert_eq!(top(&rt).as_deref(), Some("insert-menu"));
    while sent.try_recv().is_ok() {}
    right_click_line(&mut rt, 3);
    assert!(rt.state.panels.is_empty(), "closed: {:?}", top(&rt));
    right_click_line(&mut rt, 1);
    assert_eq!(top(&rt).as_deref(), Some("insert-menu"));
    while sent.try_recv().is_ok() {}
    let (x, y) = rt.find("toolbar-view").unwrap();
    rt.secondary_down(x, y);
    rt.secondary_up(x, y);
    rt.frame(1.0 / 60.0);
    rt.frame(1.0 / 60.0);
    assert!(rt.state.panels.is_empty());
    assert!(sent.try_recv().is_err(), "nothing asked");
}

// ——— The site's theme picker (sitting 19) ———

fn themes_reply(current: Value) -> Value {
    let t = |name: &str, about: &str, palette: &str| json!({ "name": name, "description": about, "palette": palette, "scheme": "light", "colors": { "paper": "#ffffff", "ink": "#111111", "accent": "#aa2222" } });
    let c = |name: &str| json!({ "name": name, "description": "", "scheme": "light", "colors": { "paper": "#ffffff", "tint": "#eeeeee", "ink": "#111111", "muted": "#777777", "accent": "#aa2222" } });
    json!({
        "themes": [
            t("paper", "Serif on warm paper, wide margins.", "paper"),
            t("lantern", "Warm type on a dark page.", "lantern"),
            t("ledger", "Plain sans headings over a book serif.", "ledger"),
            t("schematic", "Monospaced headings on blueprint grey.", "blueprint"),
        ],
        "palette": [c("blueprint"), c("dracula"), c("lantern"), c("ledger"), c("moss"), c("paper")], "pairing": [], "scale": [],
        "current": current,
        "post": true,
    })
}

/// A site's post open, its picker opened with Ctrl+Shift+T and its list answered; what was sent
/// since is drained.
fn picker_open(name: &str, rubric_md: &str, current: Value) -> (Runtime<State>, std::sync::mpsc::Receiver<Value>, PathBuf) {
    let (mut rt, sent, dir, ..) = site_runtime(name);
    std::fs::write(dir.join("rubric.md"), rubric_md).unwrap();
    cmd_key(&mut rt, 't', true);
    settle(&mut rt);
    assert!(rt.state.site_theme.open);
    let req = sent.try_recv().expect("the picker asks for the list");
    assert_eq!(req["method"], "rubric/themes");
    assert_eq!(req["params"], json!({ "site": true }));
    tell(&mut rt, Incoming::Response { id: req["id"].as_i64().unwrap(), result: Ok(themes_reply(current)) });
    settle(&mut rt);
    while sent.try_recv().is_ok() {}
    (rt, sent, dir)
}

fn previews(sent: &std::sync::mpsc::Receiver<Value>) -> Vec<Value> {
    sent.try_iter().filter(|m| m["method"] == "rubric/previewTheme").map(|m| m["params"].clone()).collect()
}

fn looked_at(rt: &Runtime<State>) -> Option<String> {
    rubric_app::site_theme::looked_at(&rt.state.site_theme).map(|t| t.name.clone())
}

fn picker_field_focused(rt: &Runtime<State>) -> bool {
    rt.elements().into_iter().any(|e| e.key.as_deref() == Some(rubric_app::site_theme::FIELD) && e.focused)
}

#[test]
fn the_palette_in_the_drawers_foot_opens_the_picker_in_the_writing_panes_place() {
    let (mut rt, _sent, dir) = drawer_with_rows("s19-palette");
    click(&mut rt, "drawer-theme");
    settle(&mut rt);
    assert!(rt.state.site_theme.open);
    assert!(!rt.state.drawer.open, "the drawer goes");
    assert!(picker_field_focused(&rt), "typing goes to the field");
    let picker = rect_of(&rt, "site-theme");
    let pane = rect_of(&rt, "writing-pane");
    assert_eq!((picker[0], picker[2]), (pane[0], pane[2]), "in the writing pane's place");
    assert_eq!(text_of(&rt, "title").as_deref(), Some("Theme"));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn walking_the_list_restyles_the_page_and_the_sites_own_row_puts_it_back() {
    let (mut rt, sent, dir) = picker_open("s19-walk", "::: theme paper palette=dracula\n", json!({ "name": "paper", "palette": "dracula" }));
    assert_eq!(looked_at(&rt).as_deref(), Some("paper"), "opens on the site's theme");
    assert!(previews(&sent).is_empty(), "the page already has it");
    press(&mut rt, Key::Down);
    press(&mut rt, Key::Down);
    assert_eq!(looked_at(&rt).as_deref(), Some("ledger"));
    assert_eq!(previews(&sent), vec![json!({ "theme": { "name": "lantern" } }), json!({ "theme": { "name": "ledger" } })]);
    press(&mut rt, Key::End);
    assert_eq!(looked_at(&rt).as_deref(), Some("schematic"));
    press(&mut rt, Key::Down);
    assert_eq!(looked_at(&rt).as_deref(), Some("schematic"), "the end holds");
    // Back on the site's own row: the site as it is, its swapped palette with it.
    press(&mut rt, Key::Home);
    assert_eq!(previews(&sent), vec![json!({ "theme": { "name": "schematic" } }), json!({})]);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn esc_puts_the_page_back_writes_nothing_and_the_writing_is_as_it_was() {
    let rubric_md = "# kept\n\n::: theme paper\n";
    let (mut rt, sent, dir) = picker_open("s19-esc", "", json!({ "name": "paper" }));
    std::fs::write(dir.join("rubric.md"), rubric_md).unwrap();
    let (text, caret) = (rt.state.edit.text.clone(), rt.state.edit.range());
    press(&mut rt, Key::Down);
    rt.ime(Ime::Commit("x".into()));
    rt.frame(1.0 / 60.0);
    press(&mut rt, Key::Escape);
    settle(&mut rt);
    assert!(!rt.state.site_theme.open);
    assert_eq!(previews(&sent).last(), Some(&json!({})), "the page goes back to the site's theme");
    assert_eq!(std::fs::read_to_string(dir.join("rubric.md")).unwrap(), rubric_md);
    assert_eq!((rt.state.edit.text.clone(), rt.state.edit.range()), (text, caret), "typing went to the field, not the writing");
    assert!(editor_focused(&rt), "the writing has the keys again");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn choosing_writes_the_theme_line_moves_the_check_and_stays_open() {
    let (mut rt, sent, dir) = picker_open("s19-choose", "", json!({ "name": "paper", "palette": "dracula" }));
    std::fs::write(dir.join("rubric.md"), "::: theme paper palette=dracula\n\n::: banner\n:::\n").unwrap();
    press(&mut rt, Key::Down);
    press(&mut rt, Key::Enter);
    settle(&mut rt);
    assert!(rt.state.site_theme.open, "choosing does not close");
    assert_eq!(std::fs::read_to_string(dir.join("rubric.md")).unwrap(), "::: theme lantern\n\n::: banner\n:::\n");
    assert_eq!(rt.state.site_theme.current.as_deref(), Some("lantern"), "the check moves");
    // The page already shows what was looked at and chosen: no second restyle.
    assert_eq!(previews(&sent), vec![json!({ "theme": { "name": "lantern" } })]);
    // A press on a row not looked at chooses it; the server draws it from the line just written.
    click(&mut rt, &rubric_app::site_theme::row_key("schematic"));
    settle(&mut rt);
    assert!(rt.state.site_theme.open);
    assert_eq!(std::fs::read_to_string(dir.join("rubric.md")).unwrap(), "::: theme schematic\n\n::: banner\n:::\n");
    assert_eq!(previews(&sent), vec![json!({})]);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn closing_keeps_the_last_choice_and_puts_back_a_row_only_looked_at() {
    let (mut rt, sent, dir) = picker_open("s20-close", "", json!({ "name": "paper" }));
    std::fs::write(dir.join("rubric.md"), "::: theme paper\n").unwrap();
    press(&mut rt, Key::Down);
    press(&mut rt, Key::Enter);
    press(&mut rt, Key::Down);
    assert_eq!(looked_at(&rt).as_deref(), Some("ledger"));
    while sent.try_recv().is_ok() {}
    click(&mut rt, "site-theme-close");
    settle(&mut rt);
    assert!(!rt.state.site_theme.open);
    assert_eq!(previews(&sent), vec![json!({})], "the page goes back to the line, which is the choice");
    assert_eq!(std::fs::read_to_string(dir.join("rubric.md")).unwrap(), "::: theme lantern\n");
    assert!(editor_focused(&rt), "the writing has the keys again");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_press_in_the_page_leaves_the_picker_open_with_the_keys() {
    let (mut rt, sent, dir) = picker_open("s20-page-press", "", json!({ "name": "paper" }));
    press(&mut rt, Key::Down);
    assert_eq!(looked_at(&rt).as_deref(), Some("lantern"));
    while sent.try_recv().is_ok() {}
    let (text, caret) = (rt.state.edit.text.clone(), rt.state.edit.range());
    // The page's press as `main.rs` hands it on: swallowed while covered, else the page's own.
    rt.update(|s, tx| {
        if rubric_app::state::covered(s) {
            rubric_app::state::page_pressed_covered(s, tx);
        } else {
            rubric_app::state::page_pressed_tx(s, tx);
        }
    });
    settle(&mut rt);
    assert!(rt.state.site_theme.open, "the picker stays open");
    assert!(!rt.state.page_has_keys, "the page does not take the keys");
    assert_eq!(looked_at(&rt).as_deref(), Some("lantern"), "the same row looked at");
    assert_eq!(rt.state.site_theme.current.as_deref(), Some("paper"), "nothing chosen");
    assert!(sent.try_recv().is_err(), "nothing sent");
    assert_eq!((rt.state.edit.text.clone(), rt.state.edit.range()), (text, caret));
    assert!(picker_field_focused(&rt));
    press(&mut rt, Key::Down);
    assert_eq!(looked_at(&rt).as_deref(), Some("ledger"), "the keys still walk the list");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn an_answer_asked_before_a_choice_does_not_put_the_old_theme_back() {
    let (mut rt, sent, dir) = picker_open("s20-late", "", json!({ "name": "paper" }));
    std::fs::write(dir.join("rubric.md"), "::: theme paper\n").unwrap();
    rt.ime(Ime::Commit("warm and bookish".into()));
    for _ in 0..4 {
        rt.frame(0.15);
    }
    let req = sent.try_iter().find(|m| m["method"] == "rubric/themes").expect("the order is asked");
    // While it is out, the field filters to a theme, which is chosen.
    rt.update(|s, tx| {
        s.site_theme.field = rune::TextEdit::new("lan");
        rubric_app::site_theme::typed(s, tx);
    });
    rt.frame(1.0 / 60.0);
    press(&mut rt, Key::Enter);
    assert_eq!(rt.state.site_theme.current.as_deref(), Some("lantern"));
    let mut late = themes_reply(json!({ "name": "paper" }));
    late["ranked"] = json!("warm and bookish");
    tell(&mut rt, Incoming::Response { id: req["id"].as_i64().unwrap(), result: Ok(late) });
    assert_eq!(rt.state.site_theme.current.as_deref(), Some("lantern"), "the check stays on the choice");
    // A palette chosen now keeps the theme chosen.
    press(&mut rt, Key::Tab);
    click(&mut rt, &rubric_app::site_theme::palette_key("moss"));
    settle(&mut rt);
    assert_eq!(std::fs::read_to_string(dir.join("rubric.md")).unwrap(), "::: theme lantern palette=moss\n");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_palette_line_naming_the_themes_own_is_cleared_by_choosing_it() {
    let (mut rt, _sent, dir) = picker_open("s20-own", "", json!({ "name": "paper", "palette": "paper" }));
    std::fs::write(dir.join("rubric.md"), "::: theme paper palette=paper\n").unwrap();
    press(&mut rt, Key::Tab);
    click(&mut rt, &rubric_app::site_theme::palette_key("paper"));
    settle(&mut rt);
    assert_eq!(std::fs::read_to_string(dir.join("rubric.md")).unwrap(), "::: theme paper\n");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_theme_line_that_cannot_be_written_is_said_and_the_site_is_left_as_it_was() {
    use std::os::unix::fs::PermissionsExt;
    let (mut rt, _sent, dir) = picker_open("s19-fail", "", json!({ "name": "paper" }));
    std::fs::write(dir.join("rubric.md"), "::: theme paper\n").unwrap();
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o555)).unwrap();
    press(&mut rt, Key::Down);
    press(&mut rt, Key::Enter);
    settle(&mut rt);
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert!(rt.state.site_theme.open);
    assert_eq!(std::fs::read_to_string(dir.join("rubric.md")).unwrap(), "::: theme paper\n");
    assert_eq!(rt.state.site_theme.current.as_deref(), Some("paper"), "the check stays");
    assert!(rt.state.flash.as_ref().is_some_and(|(said, _)| said.tone == rubric_app::draft::Tone::Warn), "the status line says so");
    std::fs::remove_dir_all(&dir).unwrap();
}

fn palettes_shown(rt: &Runtime<State>) -> Vec<String> {
    rt.state.site_theme.rows.iter().map(|&i| rt.state.site_theme.palettes[i].name.clone()).collect()
}

fn palette_looked_at(rt: &Runtime<State>) -> Option<String> {
    rubric_app::site_theme::palette_looked_at(&rt.state.site_theme).map(|c| c.name.clone())
}

#[test]
fn colors_lists_the_themes_own_palette_first_and_walking_restyles_with_it_swapped() {
    let (mut rt, sent, dir) = picker_open("s20-colors", "", json!({ "name": "schematic" }));
    click(&mut rt, "site-theme-seg-colors");
    settle(&mut rt);
    assert_eq!(palettes_shown(&rt), vec!["blueprint", "dracula", "lantern", "ledger", "moss", "paper"], "the theme's own first, then the catalog's order");
    assert_eq!(palette_looked_at(&rt).as_deref(), Some("blueprint"), "the site's palette is looked at");
    assert!(rt.find("site-theme-own-rule").is_some());
    assert!(previews(&sent).is_empty());
    press(&mut rt, Key::Down);
    press(&mut rt, Key::Up);
    assert_eq!(previews(&sent), vec![json!({ "theme": { "name": "schematic", "palette": "dracula" } }), json!({})]);
    // The field filters palettes by name, with no order by fit.
    rt.ime(Ime::Commit("mo".into()));
    rt.frame(1.0 / 60.0);
    assert_eq!(palettes_shown(&rt), vec!["moss"]);
    // Tab goes back to the themes, the field empty again.
    press(&mut rt, Key::Tab);
    assert_eq!(rt.state.site_theme.mode, rubric_app::site_theme::Mode::Theme);
    assert!(rt.state.site_theme.field.text.is_empty());
    assert_eq!(looked_at(&rt).as_deref(), Some("schematic"));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn choosing_a_palette_writes_it_and_the_themes_own_removes_it() {
    let (mut rt, _sent, dir) = picker_open("s20-palette", "", json!({ "name": "paper", "pairing": "mono" }));
    std::fs::write(dir.join("rubric.md"), "# kept\n\n::: theme paper pairing=mono\n").unwrap();
    press(&mut rt, Key::Tab);
    click(&mut rt, &rubric_app::site_theme::palette_key("moss"));
    settle(&mut rt);
    assert!(rt.state.site_theme.open);
    assert_eq!(std::fs::read_to_string(dir.join("rubric.md")).unwrap(), "# kept\n\n::: theme paper palette=moss pairing=mono\n", "the other swap is kept");
    assert_eq!(rubric_app::site_theme::current_palette(&rt.state.site_theme), Some("moss"), "the check moves");
    click(&mut rt, &rubric_app::site_theme::palette_key("paper"));
    settle(&mut rt);
    assert_eq!(std::fs::read_to_string(dir.join("rubric.md")).unwrap(), "# kept\n\n::: theme paper pairing=mono\n");
    // A theme chosen after drops every swap, and Colors starts from its own palette.
    press(&mut rt, Key::Tab);
    click(&mut rt, &rubric_app::site_theme::row_key("ledger"));
    settle(&mut rt);
    assert_eq!(std::fs::read_to_string(dir.join("rubric.md")).unwrap(), "# kept\n\n::: theme ledger\n");
    press(&mut rt, Key::Tab);
    assert_eq!(palettes_shown(&rt)[0], "ledger");
    assert_eq!(rubric_app::site_theme::current_palette(&rt.state.site_theme), Some("ledger"));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The picker opened on a site whose list answer gives the sample, the page's address known.
fn picker_with_sample(rt: &mut Runtime<State>, sent: &std::sync::mpsc::Receiver<Value>) {
    rt.state.page_url = Some("http://127.0.0.1:1415/".into());
    cmd_key(rt, 't', true);
    settle(rt);
    let req = sent.try_iter().find(|m| m["method"] == "rubric/themes").expect("asked");
    let mut reply = themes_reply(json!({ "name": "paper" }));
    reply["sample"] = json!("/posts/rubric-sample/");
    tell(rt, Incoming::Response { id: req["id"].as_i64().unwrap(), result: Ok(reply) });
    settle(rt);
    while sent.try_recv().is_ok() {}
}

#[test]
fn a_thin_post_opens_on_the_sample_marked_sample_and_a_press_in_it_moves_nothing() {
    let (mut rt, sent, dir, ..) = site_runtime("s21-thin");
    let caret = rt.state.edit.range();
    // The site has a post (`post: true`); its body is two words.
    picker_with_sample(&mut rt, &sent);
    assert!(rubric_app::site_theme::showing_sample(&rt.state));
    assert_eq!(text_of(&rt, "page-band-text").as_deref(), Some("Sample"));
    assert!(rt.find("page-band-note").is_none(), "Sample says nothing more");
    assert_eq!(fill_of(&rt, "site-theme-sample"), rt.state.look.palette.hover, "the control is shaded");
    let uri = rt.state.uri.clone();
    tell(&mut rt, Incoming::Notification { method: "rubric/clicked".into(), params: json!({ "uri": uri, "line": 6 }) });
    settle(&mut rt);
    assert_eq!(rt.state.edit.range(), caret, "the caret stays");
    assert!(picker_field_focused(&rt), "the picker keeps the keys");
    // Looking restyles the sample.
    press(&mut rt, Key::Down);
    assert_eq!(previews(&sent), vec![json!({ "theme": { "name": "lantern" } })]);
    press(&mut rt, Key::Escape);
    settle(&mut rt);
    assert!(!rubric_app::site_theme::showing_sample(&rt.state));
    // The open post is a draft: its own word is back.
    assert_eq!(text_of(&rt, "page-band-text").as_deref(), Some("Draft"));
    assert!(rt.find("page-band-note").is_some(), "Draft says it is left out");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_longer_post_opens_on_its_own_page_and_the_control_flips_to_the_sample_until_closed() {
    let (mut rt, sent, dir, ..) = site_runtime("s21-long");
    let long = "word ".repeat(rubric_app::site_theme::THIN);
    rt.update(|s, _| s.edit = rune::TextEdit::new(&long));
    picker_with_sample(&mut rt, &sent);
    assert!(!rubric_app::site_theme::showing_sample(&rt.state), "the writer's own page");
    assert_eq!(text_of(&rt, "page-band-text").as_deref(), Some("Draft"));
    assert_ne!(fill_of(&rt, "site-theme-sample"), rt.state.look.palette.hover);
    // A press flips the page and the strip in its frame, and the keys stay in the field.
    click(&mut rt, "site-theme-sample");
    assert!(rubric_app::site_theme::showing_sample(&rt.state));
    assert_eq!(text_of(&rt, "page-band-text").as_deref(), Some("Sample"));
    assert_eq!(fill_of(&rt, "site-theme-sample"), rt.state.look.palette.hover, "shaded at once");
    assert!(picker_field_focused(&rt));
    // It holds while the list is walked and a theme chosen; looking restyles the sample.
    press(&mut rt, Key::Down);
    press(&mut rt, Key::Enter);
    settle(&mut rt);
    assert!(rubric_app::site_theme::showing_sample(&rt.state));
    assert_eq!(previews(&sent), vec![json!({ "theme": { "name": "lantern" } })]);
    click(&mut rt, "site-theme-sample");
    assert!(!rubric_app::site_theme::showing_sample(&rt.state));
    assert_eq!(text_of(&rt, "page-band-text").as_deref(), Some("Draft"));
    // Flipped to the sample and closed: the writer's page is back, and the next opening starts
    // from the words again.
    click(&mut rt, "site-theme-sample");
    press(&mut rt, Key::Escape);
    settle(&mut rt);
    assert!(!rubric_app::site_theme::showing_sample(&rt.state));
    assert_eq!(text_of(&rt, "page-band-text").as_deref(), Some("Draft"));
    picker_with_sample(&mut rt, &sent);
    assert!(rt.state.site_theme.open);
    assert!(!rubric_app::site_theme::showing_sample(&rt.state));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn an_answer_with_no_sample_draws_no_control_and_shows_the_post() {
    // The post's body is two words, but the answer gives no sample.
    let (mut rt, _sent, dir) = picker_open("s21-no-sample", "", json!({ "name": "paper" }));
    rt.update(|s, _| s.page_url = Some("http://127.0.0.1:1415/".into()));
    settle(&mut rt);
    assert!(rt.find("site-theme-sample").is_none());
    assert!(rt.find("site-theme-close").is_some());
    assert!(!rubric_app::site_theme::showing_sample(&rt.state));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_site_just_made_opens_on_the_picker_once_its_server_is_there() {
    let (mut rt, sent, dir, ..) = site_runtime("s20-made");
    rt.update(|s, _| {
        s.site_theme.open_when_ready = true;
        s.waiting_for_page = true;
    });
    settle(&mut rt);
    assert!(!rt.state.site_theme.open, "not before the page is there");
    rt.update(|s, _| s.waiting_for_page = false);
    settle(&mut rt);
    assert!(rt.state.site_theme.open);
    assert!(sent.try_iter().any(|m| m["method"] == "rubric/themes"), "the list is asked");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn narrow_rows_show_the_sentence_under_the_row_looked_at_only() {
    let (mut rt, _sent, dir) = picker_open("s20-narrow", "", json!({ "name": "paper" }));
    let wide = rect_of(&rt, &rubric_app::site_theme::row_key("paper"));
    assert!(rt.find("site-theme-sentence").is_none(), "wide: the sentence is in every row");
    rt.update(|s, _| s.split = 0.35);
    settle(&mut rt);
    assert!(rt.state.site_theme.width < rubric_app::site_theme::NARROW);
    let looked = rect_of(&rt, &rubric_app::site_theme::row_key("paper"));
    let other = rect_of(&rt, &rubric_app::site_theme::row_key("lantern"));
    assert!(rt.find("site-theme-sentence").is_some());
    assert!(looked[3] > other[3], "the row looked at is taller by its sentence");
    assert_eq!(other[3], wide[3]);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn from_page_only_the_picker_is_a_column_the_page_gives_up() {
    let (mut rt, _sent, dir, ..) = site_runtime("s20-page-only");
    cmd_key(&mut rt, '3', false);
    settle(&mut rt);
    assert_eq!(rt.state.split, 0.0);
    let alone = rect_of(&rt, "page")[0];
    cmd_key(&mut rt, 't', true);
    settle(&mut rt);
    assert_eq!(rt.state.split, 0.0, "the writing stays hidden");
    let picker = rect_of(&rt, "site-theme");
    let page = rect_of(&rt, "page");
    assert_eq!((picker[0], picker[2]), (0.0, rubric_app::site_theme::COLUMN));
    assert_eq!(page[0], rubric_app::site_theme::COLUMN, "the page starts after it");
    assert!(picker_field_focused(&rt));
    press(&mut rt, Key::Escape);
    settle(&mut rt);
    assert_eq!(rect_of(&rt, "page")[0], alone, "the page has the window again");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn page_only_and_both_panes_keep_the_picker_and_writing_only_does_nothing() {
    let (mut rt, sent, dir) = picker_open("s21-views", "", json!({ "name": "paper" }));
    press(&mut rt, Key::Down);
    assert_eq!(previews(&sent).len(), 1);
    cmd_key(&mut rt, '3', false);
    settle_slide(&mut rt);
    assert!(rt.state.site_theme.open, "page only keeps it");
    assert_eq!(rt.state.split, 0.0);
    assert!(rubric_app::site_theme::in_column(&rt.state));
    let picker = rect_of(&rt, "site-theme");
    assert_eq!((picker[0], picker[2]), (0.0, rubric_app::site_theme::COLUMN));
    assert_eq!(rect_of(&rt, "page")[0], rubric_app::site_theme::COLUMN, "the page starts after the column");
    assert!(picker_field_focused(&rt));
    assert_eq!(looked_at(&rt).as_deref(), Some("lantern"), "the row looked at stays");
    assert!(previews(&sent).is_empty(), "the look stays as it was");
    cmd_key(&mut rt, '2', false);
    settle_slide(&mut rt);
    assert!(rt.state.site_theme.open, "writing only does nothing");
    assert_eq!(rt.state.split, 0.0);
    cmd_key(&mut rt, '1', false);
    settle_slide(&mut rt);
    assert!(rt.state.site_theme.open, "both panes keeps it");
    assert_eq!(rt.state.split, 0.5);
    let picker = rect_of(&rt, "site-theme");
    let pane = rect_of(&rt, "writing-pane");
    assert_eq!((picker[0], picker[2]), (pane[0], pane[2]), "in the writing pane's place");
    assert!(picker_field_focused(&rt));
    press(&mut rt, Key::Down);
    assert_eq!(looked_at(&rt).as_deref(), Some("ledger"), "the keys still walk the list");
    // The View popover alike.
    click(&mut rt, "toolbar-view");
    click(&mut rt, "row-view-write");
    settle_slide(&mut rt);
    assert!(rt.state.site_theme.open);
    assert_eq!(rt.state.split, 0.5, "writing only does nothing");
    click(&mut rt, "row-view-page");
    settle_slide(&mut rt);
    assert!(rt.state.site_theme.open);
    assert_eq!(rt.state.split, 0.0);
    assert!(rubric_app::site_theme::in_column(&rt.state));
    click(&mut rt, "row-view-both");
    settle_slide(&mut rt);
    assert!(rt.state.site_theme.open);
    assert_eq!(rt.state.split, 0.5);
    // The popover closed by a press outside it: the field has the keys, not the writing under
    // the picker.
    click(&mut rt, "toolbar-view");
    settle(&mut rt);
    assert!(!rubric_app::toolbar::view_open(&rt.state));
    assert!(rt.state.site_theme.open);
    assert!(picker_field_focused(&rt), "the field has the keys back");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn closing_restores_the_view_from_before_or_the_one_chosen_while_open() {
    // Opened from writing only and left as it was: writing only again.
    let (mut rt, _sent, dir, ..) = site_runtime("s21-restore");
    cmd_key(&mut rt, '2', false);
    settle_slide(&mut rt);
    cmd_key(&mut rt, 't', true);
    settle_slide(&mut rt);
    assert_eq!(rt.state.split, 0.5);
    cmd_key(&mut rt, '2', false);
    settle_slide(&mut rt);
    press(&mut rt, Key::Escape);
    settle_slide(&mut rt);
    assert!(!rt.state.site_theme.open);
    assert_eq!(rt.state.split, 1.0, "a writing only pressed while open does not count as a choice");
    assert!(editor_focused(&rt));
    // Opened from writing only, page only chosen while open: page only stays.
    cmd_key(&mut rt, 't', true);
    settle_slide(&mut rt);
    cmd_key(&mut rt, '3', false);
    settle_slide(&mut rt);
    press(&mut rt, Key::Escape);
    settle_slide(&mut rt);
    assert!(!rt.state.site_theme.open);
    assert_eq!(rt.state.split, 0.0);
    assert!(!rubric_app::site_theme::in_column(&rt.state));
    assert_eq!(rect_of(&rt, "page")[0], rubric_app::DIVIDER, "the page has the window again");
    // Opened from page only, both panes chosen while open: both stay.
    cmd_key(&mut rt, 't', true);
    settle_slide(&mut rt);
    cmd_key(&mut rt, '1', false);
    settle_slide(&mut rt);
    press(&mut rt, Key::Escape);
    settle_slide(&mut rt);
    assert!(!rt.state.site_theme.open);
    assert_eq!(rt.state.split, 0.5);
    assert!(editor_focused(&rt), "the writing has the keys again");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn typing_filters_at_once_and_letters_that_match_nothing_ask_nothing() {
    let (mut rt, sent, dir) = picker_open("s19-filter", "", json!({ "name": "paper" }));
    rt.ime(Ime::Commit("MONO".into()));
    rt.frame(1.0 / 60.0);
    let shown: Vec<String> = rt.state.site_theme.rows.iter().map(|&i| rt.state.site_theme.themes[i].name.clone()).collect();
    assert_eq!(shown, vec!["schematic"]);
    assert_eq!(looked_at(&rt).as_deref(), Some("schematic"), "the first match is looked at");
    assert_eq!(previews(&sent), vec![json!({ "theme": { "name": "schematic" } })]);
    rt.update(|s, tx| {
        s.site_theme.field = rune::TextEdit::new("qx");
        rubric_app::site_theme::typed(s, tx);
    });
    for _ in 0..30 {
        rt.frame(1.0 / 60.0);
    }
    assert!(rt.state.site_theme.rows.is_empty());
    assert_eq!(rubric_app::site_theme::note(&rt.state.site_theme), Some(rubric_app::site_theme::Note::NoMatch));
    assert!(sent.try_iter().all(|m| m["method"] != "rubric/themes"), "no words: no question");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn words_are_ordered_after_a_pause_and_a_late_answer_to_older_words_is_dropped() {
    let (mut rt, sent, dir) = picker_open("s19-order", "", json!({ "name": "paper" }));
    let asked = |sent: &std::sync::mpsc::Receiver<Value>| sent.try_iter().filter(|m| m["method"] == "rubric/themes").collect::<Vec<_>>();
    rt.ime(Ime::Commit("warm and".into()));
    rt.frame(0.1);
    assert!(asked(&sent).is_empty(), "nothing asked while typing");
    for _ in 0..3 {
        rt.frame(0.15);
    }
    let first = asked(&sent);
    assert_eq!(first.len(), 1);
    assert_eq!(first[0]["params"], json!({ "site": true, "words": "warm and" }));
    rt.ime(Ime::Commit(" bookish".into()));
    for _ in 0..4 {
        rt.frame(0.15);
    }
    let second = asked(&sent);
    assert_eq!(second.len(), 1, "one question a pause");
    assert_eq!(second[0]["params"]["words"], "warm and bookish");
    let ordered = |names: &[&str]| {
        let mut v = themes_reply(json!({ "name": "paper" }));
        let all = v["themes"].as_array().unwrap().clone();
        v["themes"] = names.iter().map(|n| all.iter().find(|t| t["name"] == *n).unwrap().clone()).collect();
        v["ranked"] = json!("words");
        v
    };
    // The answer to the newer words, then a late one to the older: the newer stays.
    tell(&mut rt, Incoming::Response { id: second[0]["id"].as_i64().unwrap(), result: Ok(ordered(&["lantern", "paper", "ledger", "schematic"])) });
    tell(&mut rt, Incoming::Response { id: first[0]["id"].as_i64().unwrap(), result: Ok(ordered(&["schematic", "ledger", "paper", "lantern"])) });
    let shown: Vec<String> = rt.state.site_theme.rows.iter().map(|&i| rt.state.site_theme.themes[i].name.clone()).collect();
    assert_eq!(shown, vec!["lantern", "paper", "ledger", "schematic"]);
    assert!(rubric_app::site_theme::ordered(&rt.state.site_theme));
    assert_eq!(looked_at(&rt).as_deref(), Some("lantern"), "the best fit is looked at");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn an_order_that_fails_leaves_the_whole_list_and_retry_asks_again() {
    let (mut rt, sent, dir) = picker_open("s19-retry", "", json!({ "name": "paper" }));
    rt.ime(Ime::Commit("warm and bookish".into()));
    for _ in 0..4 {
        rt.frame(0.15);
    }
    let req = sent.try_iter().find(|m| m["method"] == "rubric/themes").expect("asked");
    let mut failed = themes_reply(json!({ "name": "paper" }));
    failed["error"] = json!("no key");
    tell(&mut rt, Incoming::Response { id: req["id"].as_i64().unwrap(), result: Ok(failed) });
    assert_eq!(rt.state.site_theme.rows.len(), 4, "every theme, unordered");
    assert_eq!(rubric_app::site_theme::note(&rt.state.site_theme), Some(rubric_app::site_theme::Note::NotOrdered));
    click(&mut rt, "site-theme-retry");
    let again = sent.try_iter().find(|m| m["method"] == "rubric/themes").expect("Retry asks again");
    assert_eq!(again["params"]["words"], "warm and bookish");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn leaving_for_the_drawer_or_a_hidden_writing_puts_the_page_back() {
    let (mut rt, sent, dir) = picker_open("s19-away", "", json!({ "name": "paper" }));
    press(&mut rt, Key::Down);
    cmd_key(&mut rt, 'o', false);
    settle(&mut rt);
    assert!(!rt.state.site_theme.open && rt.state.drawer.open);
    assert_eq!(previews(&sent).last(), Some(&json!({})));
    std::fs::remove_dir_all(&dir).unwrap();
    // Opened from writing only, the page comes back for it and goes again after.
    let (mut rt, _sent, dir, ..) = site_runtime("s19-write-only");
    cmd_key(&mut rt, '2', false);
    settle(&mut rt);
    assert_eq!(rt.state.split, 1.0);
    cmd_key(&mut rt, 't', true);
    settle(&mut rt);
    assert_eq!(rt.state.split, 0.5);
    press(&mut rt, Key::Escape);
    settle(&mut rt);
    assert_eq!(rt.state.split, 1.0);
    std::fs::remove_dir_all(&dir).unwrap();
}


// The caret's line and the status line under the writing.

/// The caret's line lies wholly inside the writing's viewport, and above the status line when
/// one is drawn.
fn caret_line_shows(rt: &Runtime<State>) -> bool {
    let view = rect_of(rt, "writing");
    let line = rt.text_line("editor", rt.state.edit.range().1).expect("caret line").rect;
    let floor = rt.find("status").map_or(view[1] + view[3], |_| rect_of(rt, "status")[1]);
    line[1] >= view[1] && line[1] + line[3] <= (view[1] + view[3]).min(floor) + 0.5
}

/// A long post with the caret on its last, empty line, the writing scrolled to it.
fn at_the_bottom() -> (Runtime<State>, std::sync::mpsc::Receiver<Value>) {
    let text = long_post();
    let (mut rt, sent) = on_line(&text, text.split('\n').count() as u32 - 1);
    settle(&mut rt);
    assert!(rt.find("status").is_none());
    assert!(caret_line_shows(&rt));
    (rt, sent)
}

fn type_text(rt: &mut Runtime<State>, words: &str) {
    for c in words.chars() {
        rt.ime(Ime::Commit(c.to_string()));
        rt.frame(1.0 / 60.0);
    }
}

/// The server says no Jev key is set, about the post's last line (the file's, front matter in).
fn no_jev_key(rt: &mut Runtime<State>) {
    let line = long_post().split('\n').count() as u32 - 1;
    diagnostics(rt, json!([{ "range": { "start": { "line": line, "character": 0 }, "end": { "line": line, "character": 3 } },
        "severity": 2, "code": "jev-error", "source": "rubric", "message": "could not reach Jev: TYPESAFE_API_KEY is not set" }]));
}

#[test]
fn a_status_line_coming_up_after_a_line_typed_at_the_bottom_scrolls_the_line_above_it_in_that_frame() {
    let (mut rt, _sent) = at_the_bottom();
    type_text(&mut rt, "::: three days");
    assert!(caret_line_shows(&rt));
    // The server says something about the line a moment later: the status line comes up.
    no_jev_key(&mut rt);
    assert!(rt.find("status").is_some(), "the status line is drawn");
    assert!(caret_line_shows(&rt), "the line shows above the status line in the frame it came up");
}

#[test]
fn a_status_line_coming_up_moves_nothing_when_the_caret_line_already_shows_above_it() {
    let (mut rt, _sent) = at_the_bottom();
    type_text(&mut rt, "::: three days");
    // Room under the line: the writing scrolled down a little past it.
    let body = rect_of(&rt, "writing-body");
    let offset = rect_of(&rt, "writing")[1] - body[1];
    rt.update(move |_, tx| tx.scroll_to_y("writing", offset + 40.0));
    settle(&mut rt);
    let body_top = rect_of(&rt, "writing-body")[1];
    assert!((body[1] - body_top - 40.0).abs() < 0.5, "scrolled 40 points: {} to {body_top}", body[1]);
    no_jev_key(&mut rt);
    assert!(rt.find("status").is_some());
    assert!(caret_line_shows(&rt));
    assert_eq!(rect_of(&rt, "writing-body")[1], body_top, "nothing scrolled");
}

#[test]
fn a_status_line_coming_up_leaves_a_writing_scrolled_away_from_the_caret_where_it_is() {
    let (mut rt, _sent) = at_the_bottom();
    type_text(&mut rt, "::: three days");
    rt.update(|_, tx| tx.scroll_to_y("writing", 0.0));
    settle(&mut rt);
    let body_top = rect_of(&rt, "writing-body")[1];
    no_jev_key(&mut rt);
    assert!(rt.find("status").is_some());
    assert_eq!(rect_of(&rt, "writing-body")[1], body_top, "nothing scrolled");
}

#[test]
fn a_line_made_at_the_bottom_shows_above_a_status_line_already_up() {
    let (mut rt, _sent) = at_the_bottom();
    // A line that brings the status line up with its own keystroke.
    type_text(&mut rt, "::: new: a tide clock");
    assert!(rt.find("status").is_some(), "a new: line has its status");
    assert!(caret_line_shows(&rt));
    // Return under a status that stays.
    rt.update(|s, _| rubric_app::draft::flash(s, "Failed", rubric_app::draft::Tone::Warn, "x"));
    rt.frame(1.0 / 60.0);
    for _ in 0..3 {
        press(&mut rt, Key::Enter);
        assert!(rt.find("status").is_some());
        assert!(caret_line_shows(&rt), "the new line shows above the status line");
    }
}

fn first_run_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rubric-first-run-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn key_sheet_opens_once_when_missing_remembers_later_and_skips_when_key_present() {
    let dir = first_run_dir("key-sheet-later");
    let cfg = dir.join("cfg");
    std::fs::create_dir_all(&cfg).unwrap();
    let post = dir.join("pages/posts/a.md");
    std::fs::create_dir_all(post.parent().unwrap()).unwrap();
    std::fs::write(&post, "---\ntitle: First\n---\n\nHello world.\n").unwrap();

    let (client, sent) = rubric_app::lsp::Client::recording();
    let mut s = State::open(post.clone(), std::fs::read_to_string(&post).unwrap());
    s.width = 1000.0;
    s.height = 700.0;
    rubric_app::state::set_look(&mut s, rubric_app::theme::Look::load(Some(cfg.clone()), None, None));
    rubric_app::state::load_saved_settings(&mut s, Some(&cfg));
    rubric_app::state::connected(&mut s, client);
    let mut rt = Runtime::with_text(s, rubric_app::view, (1000.0, 700.0), Env::new(false, 1.0), rubric_app::fonts::text_system());
    rt.on_key = Some(rubric_app::editor::window_key);
    rt.frame(0.0);

    // Server reports no Jev key -> sheet opens and parks the page.
    let mut jev_id = None;
    while let Ok(m) = sent.try_recv() {
        if m["method"] == "rubric/jevKey" {
            jev_id = m["id"].as_i64();
        }
    }
    let id = jev_id.expect("rubric/jevKey requested on connect");
    rt.update(move |s, tx| {
        rubric_app::state::incoming(s, Incoming::Response { id, result: Ok(json!({ "source": "none" })) });
        rubric_app::state::follow_up(s, tx);
    });
    rt.frame(1.0 / 60.0);
    assert!(rt.state.jev_key_sheet.is_some(), "key sheet opens when no key is set");
    assert!(rt.find("key-sheet").is_some(), "key sheet drawn");
    assert!(rt.find("key-sheet-get").is_some(), "Get a key button drawn");
    assert!(rt.find("key-sheet-later").is_some(), "Later button drawn");
    assert!(rt.find("key-sheet-save").is_some(), "Save button drawn");
    assert!(!rubric_app::state::page_shown(&rt.state), "the page hides while the key sheet is open");

    // Pressing Later remembers it in app.json, closes the sheet, restores the page, and shows No Jev key on every line.
    click(&mut rt, "key-sheet-later");
    rt.frame(1.0 / 60.0);
    assert!(rt.state.jev_key_sheet.is_none());
    assert!(rt.state.jev_key_later);
    assert!(rubric_app::state::page_shown(&rt.state), "the page shows again");
    let loaded = rubric_app::settings::load_app_settings(&cfg);
    assert!(loaded.jev_key_later, "jevKeyLater persisted to app.json");
    let status = rubric_app::draft::line(&rt.state).expect("No Jev key status shown on prose line after Later");
    assert_eq!(status.actions.len(), 1, "Settings action shown");

    // Reopening with the same config dir does not show the sheet again.
    let (client2, sent2) = rubric_app::lsp::Client::recording();
    let mut s2 = State::open(post.clone(), std::fs::read_to_string(&post).unwrap());
    s2.width = 1000.0;
    s2.height = 700.0;
    rubric_app::state::set_look(&mut s2, rubric_app::theme::Look::load(Some(cfg.clone()), None, None));
    rubric_app::state::load_saved_settings(&mut s2, Some(&cfg));
    rubric_app::state::connected(&mut s2, client2);
    let mut jev_id2 = None;
    while let Ok(m) = sent2.try_recv() {
        if m["method"] == "rubric/jevKey" {
            jev_id2 = m["id"].as_i64();
        }
    }
    rubric_app::state::incoming(&mut s2, Incoming::Response { id: jev_id2.unwrap(), result: Ok(json!({ "source": "none" })) });
    assert!(s2.jev_key_sheet.is_none(), "sheet does not reopen after Later");
    assert!(rubric_app::draft::line(&s2).is_some(), "No Jev key status persists across sessions");

    // Fresh config where server reports a key ("file" or "environment") never opens the sheet.
    let cfg_with_key = dir.join("cfg-with-key");
    std::fs::create_dir_all(&cfg_with_key).unwrap();
    let (client3, sent3) = rubric_app::lsp::Client::recording();
    let mut s3 = State::open(post, "Hello.".into());
    rubric_app::state::set_look(&mut s3, rubric_app::theme::Look::load(Some(cfg_with_key.clone()), None, None));
    rubric_app::state::load_saved_settings(&mut s3, Some(&cfg_with_key));
    rubric_app::state::connected(&mut s3, client3);
    let mut jev_id3 = None;
    while let Ok(m) = sent3.try_recv() {
        if m["method"] == "rubric/jevKey" {
            jev_id3 = m["id"].as_i64();
        }
    }
    rubric_app::state::incoming(&mut s3, Incoming::Response { id: jev_id3.unwrap(), result: Ok(json!({ "source": "file" })) });
    assert!(s3.jev_key_sheet.is_none(), "sheet stays closed when key exists");
    assert!(rubric_app::draft::line(&s3).is_none());
}

#[test]
fn key_sheet_waits_for_theme_picker_and_checks_key_before_saving() {
    let dir = first_run_dir("key-sheet-check");
    let cfg = dir.join("cfg");
    std::fs::create_dir_all(&cfg).unwrap();
    let post = dir.join("pages/posts/a.md");
    std::fs::create_dir_all(post.parent().unwrap()).unwrap();
    std::fs::write(&post, "---\ntitle: First\n---\n\nHello.\n").unwrap();

    let (client, sent) = rubric_app::lsp::Client::recording();
    let mut s = State::open(post.clone(), std::fs::read_to_string(&post).unwrap());
    s.width = 1000.0;
    s.height = 700.0;
    s.site_theme.open = true;
    rubric_app::state::set_look(&mut s, rubric_app::theme::Look::load(Some(cfg.clone()), None, None));
    rubric_app::state::connected(&mut s, client);
    let mut rt = Runtime::with_text(s, rubric_app::view, (1000.0, 700.0), Env::new(false, 1.0), rubric_app::fonts::text_system());
    rt.on_key = Some(rubric_app::editor::window_key);
    rt.frame(0.0);

    let mut jev_id = None;
    while let Ok(m) = sent.try_recv() {
        if m["method"] == "rubric/jevKey" {
            jev_id = m["id"].as_i64();
        }
    }
    rt.update(move |s, tx| {
        rubric_app::state::incoming(s, Incoming::Response { id: jev_id.unwrap(), result: Ok(json!({ "source": "none" })) });
        rubric_app::state::follow_up(s, tx);
    });
    rt.frame(1.0 / 60.0);
    assert!(rt.state.jev_key_sheet.is_none(), "sheet waits while theme picker is open");

    // Closing the theme picker opens the pending key sheet.
    rt.update(|s, tx| rubric_app::site_theme::leave(s, tx));
    rt.frame(1.0 / 60.0);
    assert!(rt.state.jev_key_sheet.is_some(), "sheet opens once theme picker closes");

    // Refused key stays in the sheet, shows error, and writes no file.
    rt.update(|s, _| {
        s.jev_key_sheet.as_mut().unwrap().edit = rune::TextEdit::new("bad-key");
    });
    rt.frame(1.0 / 60.0);
    click(&mut rt, "key-sheet-save");
    rt.frame(1.0 / 60.0);
    let mut check_id = None;
    while let Ok(m) = sent.try_recv() {
        if m["method"] == "rubric/checkKey" {
            assert_eq!(m["params"]["key"], "bad-key");
            check_id = m["id"].as_i64();
        }
    }
    let cid = check_id.expect("rubric/checkKey sent");
    rt.update(move |s, tx| {
        rubric_app::state::incoming(s, Incoming::Response { id: cid, result: Ok(json!({ "status": "refused" })) });
        rubric_app::state::follow_up(s, tx);
    });
    rt.frame(1.0 / 60.0);
    assert!(rt.state.jev_key_sheet.is_some(), "sheet stays open on refused key");
    assert!(rt.find("key-sheet-error").is_some(), "refused error shown");
    assert_eq!(rubric_app::settings::read_jev_key_file(&cfg), None, "refused key is never written");

    // Unreachable key is saved and reported in a flash.
    rt.update(|s, _| {
        s.jev_key_sheet.as_mut().unwrap().edit = rune::TextEdit::new("offline-key");
    });
    rt.frame(1.0 / 60.0);
    click(&mut rt, "key-sheet-save");
    rt.frame(1.0 / 60.0);
    let mut check_id2 = None;
    while let Ok(m) = sent.try_recv() {
        if m["method"] == "rubric/checkKey" {
            check_id2 = m["id"].as_i64();
        }
    }
    let cid2 = check_id2.expect("second rubric/checkKey sent");
    rt.update(move |s, tx| {
        rubric_app::state::incoming(s, Incoming::Response { id: cid2, result: Ok(json!({ "status": "unreachable", "message": "offline" })) });
        rubric_app::state::follow_up(s, tx);
    });
    rt.frame(1.0 / 60.0);
    assert!(rt.state.jev_key_sheet.is_none(), "sheet closes when saved offline");
    assert_eq!(rubric_app::settings::read_jev_key_file(&cfg).as_deref(), Some("offline-key"));
    assert!(rt.state.flash.is_some(), "offline save reported");
    let mut refreshed = false;
    while let Ok(m) = sent.try_recv() {
        if m["method"] == "rubric/jevKey" && m["params"]["refresh"] == true {
            refreshed = true;
        }
    }
    assert!(refreshed, "saving key asks server to refresh Jev errors");
}

#[test]
fn settings_key_save_checks_before_writing_and_handles_refused_and_unreachable() {
    let dir = first_run_dir("settings-key-check");
    let cfg = dir.join("cfg");
    std::fs::create_dir_all(&cfg).unwrap();
    let checked = std::rc::Rc::new(std::cell::RefCell::new(Vec::<String>::new()));
    let c = checked.clone();
    let mut st = rubric_app::settings::SettingsState::for_config(Some(cfg.clone()), false);
    st.on_check_key = Some(Box::new(move |k| c.borrow_mut().push(k)));
    let mut rt = Runtime::with_text(
        st,
        rubric_app::settings::view,
        (rubric_app::settings::WINDOW_WIDTH, rubric_app::settings::WINDOW_HEIGHT),
        Env::new(false, 1.0),
        rubric_app::fonts::text_system(),
    );
    rt.frame(0.0);

    rt.update(|s, tx| rubric_app::settings::start_change_key(s, tx));
    rt.update(|s, _| s.key_edit = rune::TextEdit::new("bad-key"));
    rt.frame(1.0 / 60.0);
    rt.update(|s, tx| rubric_app::settings::commit_change_key(s, tx));
    rt.frame(1.0 / 60.0);
    assert_eq!(*checked.borrow(), vec!["bad-key"]);
    assert!(rt.state.key_checking);
    assert_eq!(rubric_app::settings::read_jev_key_file(&cfg), None);

    // Refused keeps field open with error and writes nothing.
    rt.update(|s, tx| rubric_app::settings::apply_key_check(s, rubric_app::settings::KeyCheckResult::Refused, tx));
    rt.frame(1.0 / 60.0);
    assert!(rt.state.key_editing);
    assert!(rt.find("settings-jev-error").is_some());
    assert_eq!(rubric_app::settings::read_jev_key_file(&cfg), None);

    // Unreachable saves and shows notice.
    rt.update(|s, _| s.key_edit = rune::TextEdit::new("offline-key"));
    rt.update(|s, tx| rubric_app::settings::commit_change_key(s, tx));
    rt.update(|s, tx| rubric_app::settings::apply_key_check(s, rubric_app::settings::KeyCheckResult::Unreachable("offline".into()), tx));
    rt.frame(1.0 / 60.0);
    assert!(!rt.state.key_editing);
    assert_eq!(rubric_app::settings::read_jev_key_file(&cfg).as_deref(), Some("offline-key"));
    assert!(rt.find("settings-jev-notice").is_some());

    // Ok saves cleanly with no notice.
    rt.update(|s, tx| rubric_app::settings::start_change_key(s, tx));
    rt.update(|s, _| s.key_edit = rune::TextEdit::new("good-key-1234"));
    rt.update(|s, tx| rubric_app::settings::commit_change_key(s, tx));
    rt.update(|s, tx| rubric_app::settings::apply_key_check(s, rubric_app::settings::KeyCheckResult::Ok, tx));
    rt.frame(1.0 / 60.0);
    assert!(!rt.state.key_editing);
    assert_eq!(rubric_app::settings::read_jev_key_file(&cfg).as_deref(), Some("good-key-1234"));
    assert!(rt.find("settings-jev-notice").is_none());
}

#[test]
fn no_drafting_tool_surfaces_on_new_line_and_in_settings() {
    let mut rt = runtime("::: new: a tide clock\n:::\n", 5);
    let (client, sent) = rubric_app::lsp::Client::recording();
    rubric_app::state::connected(&mut rt.state, client);
    let mut h_id = None;
    while let Ok(m) = sent.try_recv() {
        if m["method"] == "rubric/harnesses" {
            h_id = m["id"].as_i64();
        }
    }
    rt.update(move |s, _| {
        rubric_app::state::incoming(s, Incoming::Response {
            id: h_id.unwrap(),
            result: Ok(json!([
                { "name": "claude", "label": "Claude Code", "version": null },
                { "name": "opencode", "label": "OpenCode", "version": null },
                { "name": "codex", "label": "Codex", "version": null },
                { "name": "antigravity", "label": "Antigravity", "version": null },
                { "name": "pi", "label": "Pi", "version": null }
            ])),
        });
    });
    rt.frame(1.0 / 60.0);
    assert!(rubric_app::state::no_drafting_tool(&rt.state));
    let said = rubric_app::draft::line(&rt.state).expect("status shown on new: line");
    assert_eq!(said.actions.len(), 1, "Settings action offered");
    let opened = std::rc::Rc::new(std::cell::Cell::new(0));
    let o = opened.clone();
    rt.update(move |s, _| s.on_open_settings = Some(Box::new(move |_| o.set(o.get() + 1))));
    rt.update(|s, tx| rubric_app::draft::status_pressed(s, 0, tx));
    assert_eq!(opened.get(), 1, "Settings opens from No drafting tool status");

    // Settings Drafting section notes the five supported tools when none is installed.
    let snap = rubric_app::state::settings_snapshot(&rt.state);
    let mut srt = Runtime::with_text(
        rubric_app::settings::SettingsState::for_config(None, false),
        rubric_app::settings::view,
        (rubric_app::settings::WINDOW_WIDTH, rubric_app::settings::WINDOW_HEIGHT),
        Env::new(false, 1.0),
        rubric_app::fonts::text_system(),
    );
    srt.update(move |s, tx| { s.apply_snapshot(snap, tx); });
    srt.frame(1.0 / 60.0);
    assert!(srt.find("settings-drafting-none").is_some(), "Settings lists the five drafting tools when none installed");
}

#[test]
fn hugo_not_fetched_shows_in_page_pane_with_retry_and_clears_when_serving() {
    let mut rt = runtime("Hello.\n", 0);
    let (client, sent) = rubric_app::lsp::Client::recording();
    rubric_app::state::connected(&mut rt.state, client);
    while sent.try_recv().is_ok() {}
    rt.frame(1.0 / 60.0);

    rt.update(|s, tx| {
        rubric_app::state::incoming(s, Incoming::Notification {
            method: "rubric/serving".into(),
            params: json!({ "problem": "Hugo 0.169.0 not downloaded: offline" }),
        });
        rubric_app::state::follow_up(s, tx);
    });
    rt.frame(1.0 / 60.0);
    assert!(rt.find("page-problem").is_some(), "Hugo problem drawn in page pane");
    assert!(rt.find("hugo-retry").is_some(), "Retry button drawn in page pane");
    assert!(!rubric_app::state::page_shown(&rt.state), "the page hides while Hugo's problem shows");

    click(&mut rt, "hugo-retry");
    rt.frame(1.0 / 60.0);
    assert!(rt.state.hugo_retrying);
    let msg = sent.try_recv().expect("rubric/retryHugo sent");
    assert_eq!(msg["method"], "rubric/retryHugo");

    rt.update(|s, tx| {
        rubric_app::state::incoming(s, Incoming::Notification {
            method: "rubric/serving".into(),
            params: json!({ "url": "http://127.0.0.1:1415/" }),
        });
        rubric_app::state::follow_up(s, tx);
    });
    rt.frame(1.0 / 60.0);
    assert!(rt.find("page-problem").is_none(), "Hugo problem clears once serving");
    assert!(!rt.state.hugo_retrying);
    assert!(rubric_app::state::page_shown(&rt.state), "the page shows once Hugo serves");
}

#[test]
fn every_core_problem_code_is_underlined_at_its_range_in_ink() {
    let lines = [
        "hide: [comments",
        "::: tide-clock",
        "::: quot",
        "::: quote size=",
        "::: quote color=red",
        "::: quote size=large size=normal",
        "::: quote size=huge",
        "::: callout kind=note",
        ":::",
        "::: quote",
        "::: header",
        "::: sash",
        "::: quote variant=missing",
        "::: theme",
        "::: theme papermod",
    ];
    let text = format!("{}\n", lines.join("\n"));
    let specs: [(&str, usize, usize, usize); 15] = [
        ("bad-front-matter", 0, 0, 15),
        ("unknown-part", 1, 4, 14),
        ("unfinished-part", 2, 4, 8),
        ("unfinished-setting", 3, 4, 15),
        ("unknown-setting", 4, 10, 15),
        ("duplicate-setting", 5, 21, 25),
        ("value-not-allowed", 6, 15, 19),
        ("unclosed-block", 7, 0, 21),
        ("stray-closer", 8, 0, 3),
        ("no-children", 9, 0, 9),
        ("wrong-place", 10, 4, 10),
        ("other-skin", 11, 4, 8),
        ("gone-variant", 12, 18, 25),
        ("theme-unpicked", 13, 0, 9),
        ("second-theme", 14, 0, 18),
    ];

    let mut rt = runtime(&text, 0);
    let uri = rt.state.uri.clone();
    let diags: Vec<serde_json::Value> = specs
        .iter()
        .map(|(code, line, sc, ec)| {
            json!({
                "range": { "start": { "line": line, "character": sc }, "end": { "line": line, "character": ec } },
                "severity": 2,
                "code": code,
                "source": "rubric",
                "message": format!("problem {code}"),
            })
        })
        .collect();
    rt.update(move |s, _| {
        rubric_app::state::incoming(
            s,
            Incoming::Notification {
                method: "textDocument/publishDiagnostics".into(),
                params: json!({ "uri": uri, "version": s.version, "diagnostics": diags }),
            },
        );
    });
    rt.frame(1.0 / 60.0);

    let ink = rt.state.look.palette.ink.alpha(0.55);
    assert_eq!(rt.state.problems.len(), 15, "all fifteen core codes stored");
    for (code, line, sc, ec) in specs {
        let a = rubric_app::position::byte_at(&rt.state.edit.text, line as u32, sc as u32);
        let b = rubric_app::position::byte_at(&rt.state.edit.text, line as u32, ec as u32);
        let found = rt.state.spans.iter().any(|sp| sp.start as usize == a && sp.end as usize == b && sp.underline == Some(ink));
        assert!(found, "{code} missing ink underline at {a}..{b}");
    }

    // Plain Markdown mode still draws every problem underline.
    rt.update(|s, _| {
        s.markdown_mode = rubric_app::markdown::MarkdownMode::Plain;
        s.spans = rubric_app::state::spans(s);
    });
    rt.frame(1.0 / 60.0);
    let underlined = rt.state.spans.iter().filter(|sp| sp.underline == Some(ink)).count();
    assert_eq!(underlined, 15, "all fifteen underlines stay in Plain mode");
}

#[test]
fn the_problem_tip_applies_its_fix_on_tab_and_on_a_press_across_two_problems() {
    let text = "---\ntitle: Post\n---\n\n::: quote color=red size=huge\nWords.\n:::\n";
    // The caret on `color`.
    let mut rt = runtime(text, 11);
    let (client, sent) = rubric_app::lsp::Client::recording();
    rubric_app::state::connected(&mut rt.state, client);
    while sent.try_recv().is_ok() {}
    let shift = rt.state.post.line_offset(&rt.state.edit.text);
    assert!(shift > 0, "front matter shifts body lines");

    let uri = rt.state.uri.clone();
    let v1 = rt.state.version;
    rt.update(move |s, _| {
        rubric_app::state::incoming(
            s,
            Incoming::Notification {
                method: "textDocument/publishDiagnostics".into(),
                params: json!({
                    "uri": uri,
                    "version": v1,
                    "diagnostics": [
                        {
                            "range": { "start": { "line": shift, "character": 10 }, "end": { "line": shift, "character": 15 } },
                            "severity": 2,
                            "code": "unknown-setting",
                            "source": "rubric",
                            "message": "quote has no setting \"color\"",
                            "data": { "fix": { "title": "Remove color", "range": { "start": { "line": shift, "character": 9 }, "end": { "line": shift, "character": 19 } }, "newText": "" } }
                        },
                        {
                            "range": { "start": { "line": shift, "character": 25 }, "end": { "line": shift, "character": 29 } },
                            "severity": 2,
                            "code": "value-not-allowed",
                            "source": "rubric",
                            "message": "size takes normal, large",
                            "data": { "fix": { "title": "Use normal", "range": { "start": { "line": shift, "character": 25 }, "end": { "line": shift, "character": 29 } }, "newText": "normal" } }
                        }
                    ]
                }),
            },
        );
    });
    rt.frame(1.0 / 60.0);

    assert!(rt.find("row-problem-fix").is_some(), "the tip under the word offers its fix");
    assert!(rubric_app::draft::line(&rt.state).is_none(), "the bottom line does not repeat it");

    // Tab applies the first fix.
    press(&mut rt, Key::Tab);
    assert_eq!(rt.state.edit.text, "::: quote size=huge\nWords.\n:::\n");
    assert!(rt.state.panels.is_empty(), "no tip until the server replies");
    let did_change = std::iter::from_fn(|| sent.try_recv().ok()).any(|m| m["method"] == "textDocument/didChange");
    assert!(did_change, "fix sends didChange");

    // Server sends updated diagnostics with only the second problem remaining.
    let uri = rt.state.uri.clone();
    let v2 = rt.state.version;
    rt.update(move |s, _| {
        rubric_app::state::incoming(
            s,
            Incoming::Notification {
                method: "textDocument/publishDiagnostics".into(),
                params: json!({
                    "uri": uri,
                    "version": v2,
                    "diagnostics": [{
                        "range": { "start": { "line": shift, "character": 15 }, "end": { "line": shift, "character": 19 } },
                        "severity": 2,
                        "code": "value-not-allowed",
                        "source": "rubric",
                        "message": "size takes normal, large",
                        "data": { "fix": { "title": "Use normal", "range": { "start": { "line": shift, "character": 15 }, "end": { "line": shift, "character": 19 } }, "newText": "normal" } }
                    }]
                }),
            },
        );
    });
    rt.frame(1.0 / 60.0);

    // The caret onto `huge`: its tip.
    rt.update(|s, _| {
        s.edit.set_caret(16);
        rubric_app::state::moved(s);
    });
    rt.frame(1.0 / 60.0);

    // A press on the tip's fix applies the second fix.
    click(&mut rt, "row-problem-fix");
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.edit.text, "::: quote size=normal\nWords.\n:::\n");

    // Server sends empty diagnostics: underlines and status are gone.
    let uri = rt.state.uri.clone();
    let v3 = rt.state.version;
    rt.update(move |s, _| {
        rubric_app::state::incoming(
            s,
            Incoming::Notification {
                method: "textDocument/publishDiagnostics".into(),
                params: json!({ "uri": uri, "version": v3, "diagnostics": [] }),
            },
        );
    });
    rt.frame(1.0 / 60.0);
    assert!(rt.state.problems.is_empty());
    assert!(rubric_app::draft::line(&rt.state).is_none());
    assert!(!rt.state.spans.iter().any(|sp| sp.underline.is_some()));
}

#[test]
fn typing_on_a_problem_line_clears_underline_until_fresh_answer_and_edits_above_shift_it() {
    let text = "Intro.\n::: quote size=huge\nWords.\n:::\n";
    let mut rt = runtime(text, 0);
    let uri = rt.state.uri.clone();
    let v1 = rt.state.version;
    rt.update(move |s, _| {
        rubric_app::state::incoming(
            s,
            Incoming::Notification {
                method: "textDocument/publishDiagnostics".into(),
                params: json!({
                    "uri": uri,
                    "version": v1,
                    "diagnostics": [{
                        "range": { "start": { "line": 1, "character": 15 }, "end": { "line": 1, "character": 19 } },
                        "severity": 2,
                        "code": "value-not-allowed",
                        "source": "rubric",
                        "message": "size takes normal, large"
                    }]
                }),
            },
        );
    });
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.spans.iter().filter(|sp| sp.underline.is_some()).count(), 1);

    // Typing on line 0 shifts line 1's underline forward without clearing it.
    rt.ime(rune::Ime::Commit("New ".into()));
    rt.frame(1.0 / 60.0);
    let ul = rt.state.spans.iter().find(|sp| sp.underline.is_some()).expect("underline kept and shifted");
    assert_eq!(&rt.state.edit.text[ul.start as usize..ul.end as usize], "huge");

    // Moving to line 1 and typing suppresses its underline and status until a fresh answer arrives.
    // Inside the word, not at its end, where a value being typed is offered values instead.
    let line1_end = rt.state.edit.line_range(1).end - 1;
    rt.update(move |s, _| {
        s.edit.set_caret(line1_end);
        rubric_app::state::moved(s);
    });
    rt.frame(1.0 / 60.0);
    assert!(rt.find("row-problem-fix").is_none() && rt.state.panels.first().is_some_and(|p| p.id == "problem"), "the tip shows before typing");

    rt.ime(rune::Ime::Commit("r".into()));
    rt.frame(1.0 / 60.0);
    assert!(!rt.state.spans.iter().any(|sp| sp.underline.is_some()), "no underline on line being typed");
    assert!(rt.state.panels.is_empty(), "no tip on line being typed");

    // A stale notification for an earlier version must not bring the underline back.
    let uri = rt.state.uri.clone();
    let stale_v = rt.state.version - 1;
    rt.update(move |s, _| {
        rubric_app::state::incoming(
            s,
            Incoming::Notification {
                method: "textDocument/publishDiagnostics".into(),
                params: json!({
                    "uri": uri,
                    "version": stale_v,
                    "diagnostics": [{
                        "range": { "start": { "line": 1, "character": 15 }, "end": { "line": 1, "character": 19 } },
                        "severity": 2,
                        "code": "value-not-allowed",
                        "source": "rubric",
                        "message": "size takes normal, large"
                    }]
                }),
            },
        );
    });
    rt.frame(1.0 / 60.0);
    assert!(!rt.state.spans.iter().any(|sp| sp.underline.is_some()), "stale answer dropped");
}

#[test]
#[ignore]
fn real_stub_server_underlines_and_fixes_problems_end_to_end() {
    let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_path_buf();
    let site = std::env::temp_dir().join(format!("rubric-s25-e2e-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&site);
    std::fs::create_dir_all(site.join("pages/posts")).unwrap();
    for f in ["rubric.md", "hugo.toml"] {
        std::fs::copy(repo.join("sites/app-slice").join(f), site.join(f)).unwrap();
    }
    let body = "---\ntitle: Problems\n---\n\n::: quote color=red size=huge\nWords.\n:::\n\n::: callout kind=note\nUnclosed.\n";
    let post = site.join("pages/posts/problems.md");
    std::fs::write(&post, body).unwrap();

    let (tx, rx) = std::sync::mpsc::channel::<Incoming>();
    let client = rubric_app::lsp::Client::start(&repo, &site, true, move |m| {
        let _ = tx.send(m);
    })
    .expect("stub server starts");

    let mut s = State::open(post.clone(), body.to_string());
    // The caret on `color`.
    s.edit.set_caret(11);
    s.width = 1280.0;
    let mut rt = Runtime::with_text(s, rubric_app::view, (1280.0, 820.0), Env::new(false, 1.0), rubric_app::fonts::text_system());
    rubric_app::state::connected(&mut rt.state, client);
    rt.frame(1.0 / 60.0);

    // The fix the tip under the caret's word offers.
    let tip_fix = |s: &State| s.panels.first().filter(|p| p.id == "problem").and_then(|p| p.rows.iter().find_map(|r| match r {
        rubric_app::panel::Row::Item(i) => Some(i.label.clone()),
        _ => None,
    }));
    let drain_until = |rt: &mut Runtime<State>, pred: &dyn Fn(&State) -> bool| {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while !pred(&rt.state) && std::time::Instant::now() < deadline {
            if let Ok(msg) = rx.recv_timeout(std::time::Duration::from_millis(50)) {
                rt.update(move |s, tx| {
                    rubric_app::state::incoming(s, msg);
                    rubric_app::state::follow_up(s, tx);
                });
                rt.frame(1.0 / 60.0);
            }
        }
        assert!(pred(&rt.state), "timed out waiting for server diagnostics: {:?}", rt.state.problems);
    };

    // Wait for initial 3 problems (unknown-setting, value-not-allowed, unclosed-block).
    drain_until(&mut rt, &|s| s.problems.len() == 3);
    assert_eq!(rt.state.spans.iter().filter(|sp| sp.underline.is_some()).count(), 3);
    assert_eq!(tip_fix(&rt.state).as_deref(), Some("Remove color"));

    // Tab 1: removes `color=red`.
    press(&mut rt, Key::Tab);
    drain_until(&mut rt, &|s| s.problems.len() == 2 && !s.problems[0].suppressed);
    assert_eq!(rt.state.edit.text.lines().next().unwrap(), "::: quote size=huge");
    let huge = rt.state.edit.text.find("huge").unwrap() + 1;
    rt.update(move |s, _| {
        s.edit.set_caret(huge);
        rubric_app::state::moved(s);
    });
    rt.frame(1.0 / 60.0);
    assert_eq!(tip_fix(&rt.state).as_deref(), Some("Use normal"));

    // Tab 2: replaces `huge` with `normal`.
    press(&mut rt, Key::Tab);
    drain_until(&mut rt, &|s| s.problems.len() == 1 && s.problems[0].code == "unclosed-block");
    assert_eq!(rt.state.edit.text.lines().next().unwrap(), "::: quote size=normal");

    // Move caret to `::: callout kind=note` and press Tab 3: adds closing `:::`.
    let callout_at = rt.state.edit.text.find("::: callout").unwrap() + 4;
    rt.update(move |s, _| {
        s.edit.set_caret(callout_at);
        rubric_app::state::moved(s);
    });
    rt.frame(1.0 / 60.0);
    assert_eq!(tip_fix(&rt.state).as_deref(), Some("Add :::"));
    press(&mut rt, Key::Tab);
    drain_until(&mut rt, &|s| s.problems.is_empty());
    assert!(rt.state.edit.text.contains("Unclosed.\n:::"));
    assert!(!rt.state.spans.iter().any(|sp| sp.underline.is_some()));

    if let Some(c) = rt.state.client.take() {
        c.stop();
    }
    let _ = std::process::Command::new("bun").arg(repo.join("src/cli.ts")).arg("stop").arg(&site).current_dir(&repo).output();
    let _ = std::fs::remove_dir_all(&site);
}

/// A starter sent for an empty block below front matter is drawn at the end of its opening line,
/// Tab puts it in, and a typed character leaves none behind.
#[test]
fn an_empty_blocks_starter_is_drawn_and_tab_puts_it_in() {
    let text = "---\ntitle: \"A\"\n---\n\nIntro\n::: steps\n:::\n";
    let mut rt = runtime(text, 0);
    let body_len = "Intro\n::: steps".len();
    rt.state.edit.set_caret(body_len);
    let uri = rt.state.uri.clone();
    let note = rubric_app::lsp::Incoming::Notification {
        method: "rubric/starters".into(),
        params: serde_json::json!({ "uri": uri, "starters": [
            { "line": 5, "close": 6, "opener": "::: steps", "part": "steps", "body": ["### The first step", "", "What to do."] },
        ], "own": [] }),
    };
    assert!(rubric_app::state::incoming(&mut rt.state, note));
    rt.frame(1.0 / 60.0);
    assert!(rt.find("starter").is_some(), "drawn at the end of `::: steps`");

    press(&mut rt, Key::Tab);
    assert_eq!(rt.state.edit.text, "Intro\n::: steps\n### The first step\n\nWhat to do.\n:::\n");
    assert!(rt.find("starter").is_none());

    // Undone, then a character typed on the opening line: nothing drawn, Tab fills nothing.
    rt.state.edit.undo();
    rt.state.edit.set_caret(body_len);
    rt.ime(Ime::Commit("s".into()));
    rt.frame(1.0 / 60.0);
    assert!(rt.find("starter").is_none());
    press(&mut rt, Key::Tab);
    assert!(!rt.state.edit.text.contains("The first step"));
}

// Sitting 27: pages, tags, and the header's links.

/// The next message the app sent with `method`, skipping the rest.
fn sent_method(sent: &std::sync::mpsc::Receiver<Value>, method: &str) -> Value {
    std::iter::from_fn(|| sent.try_recv().ok()).find(|m| m["method"] == method).unwrap_or_else(|| panic!("no {method} sent"))
}

/// A site with Home, About, and three posts, two tagged Cooking, one Raising kids.
fn tagged_site(name: &str) -> (Runtime<State>, std::sync::mpsc::Receiver<Value>, PathBuf, Vec<PathBuf>) {
    let (mut rt, sent, dir, home, first, second) = site_runtime(name);
    let about = dir.join("pages/about.md");
    let third = dir.join("pages/posts/third.md");
    std::fs::write(&about, "---\ntitle: About\n---\n\nMe.\n").unwrap();
    std::fs::write(&first, "---\ntitle: First walk\ntags: [Cooking]\n---\n\nFirst body.\n").unwrap();
    std::fs::write(&second, "---\n# kept\ntitle: Second walk\ntags: [cooking, Raising kids]\ndate: 2025-11-04\n---\n\nSecond body.\n").unwrap();
    std::fs::write(&third, "---\ntitle: Third walk\n---\n\nThird body.\n").unwrap();
    let uri = rubric_app::state::file_uri;
    let reply = json!({
        "site": "Low Tide",
        "pages": [
            { "uri": uri(&home), "kind": "home", "title": "Low Tide", "draft": false },
            { "uri": uri(&about), "kind": "page", "title": "About", "draft": false },
            { "uri": uri(&first), "kind": "post", "title": "First walk", "date": "2026-06-12", "draft": false, "tags": ["Cooking"] },
            { "uri": uri(&second), "kind": "post", "title": "Second walk", "date": "2025-11-04", "draft": false, "tags": ["cooking", "Raising kids"] },
            { "uri": uri(&third), "kind": "post", "title": "Third walk", "date": "2025-01-01", "draft": false },
        ],
        "tags": [
            { "name": "Cooking", "slug": "cooking", "count": 2 },
            { "name": "Raising kids", "slug": "raising-kids", "count": 1 },
        ],
    });
    cmd_key(&mut rt, 'o', false);
    settle(&mut rt);
    let req = sent_method(&sent, "rubric/pages");
    answer(&mut rt, &req, reply);
    settle(&mut rt);
    (rt, sent, dir, vec![home, about, first, second, third])
}

/// Presses the drawer's Tags heading.
fn press_tags(rt: &mut Runtime<State>) {
    let (x, y) = rt.find("drawer-tags-toggle").expect("a Tags heading");
    tap(rt, x, y);
    settle(rt);
}

/// The kind of the row the drawer's keys are on.
fn keys_on(rt: &Runtime<State>) -> String {
    rubric_app::drawer::rows(&rt.state)[rt.state.drawer.selected].kind.clone()
}

#[test]
fn tags_start_closed_open_and_close_on_their_heading_and_keys_skip_them_closed() {
    let (mut rt, _sent, dir, _) = tagged_site("s27-tags-toggle");
    let tag_rows = |rt: &Runtime<State>| rubric_app::drawer::rows(&rt.state).iter().filter(|e| e.kind == "tag").count();
    assert!(!rt.state.drawer.tags_open);
    assert_eq!(tag_rows(&rt), 0, "closed, no tag is a row");

    // Closed: Down from About goes straight to the first post.
    let about = row_at(&rt, "About");
    rt.update(move |s, _| { s.drawer.selected = about; s.drawer.moved = true; });
    press(&mut rt, Key::Down);
    assert_eq!(keys_on(&rt), "post");

    press_tags(&mut rt);
    assert!(rt.state.drawer.tags_open);
    assert_eq!(tag_rows(&rt), 2);
    assert!(rt.find(&format!("drawer-row-{}", row_at(&rt, "Cooking"))).is_some(), "open, the tags are drawn");
    let about = row_at(&rt, "About");
    rt.update(move |s, _| { s.drawer.selected = about; s.drawer.selected_uri = None; });
    press(&mut rt, Key::Down);
    assert_eq!(keys_on(&rt), "tag", "open, Down reaches a tag");

    // A tag pressed, then the group closed: the keys leave the tags and the posts are all back.
    let cooking = row_at(&rt, "Cooking");
    rt.update(move |s, tx| rubric_app::drawer::open_row(s, cooking, tx));
    settle(&mut rt);
    assert_eq!(rt.state.drawer.tag.as_deref(), Some("cooking"));
    press_tags(&mut rt);
    assert!(!rt.state.drawer.tags_open);
    assert_eq!(tag_rows(&rt), 0);
    assert_eq!(rt.state.drawer.tag, None);
    assert_ne!(keys_on(&rt), "tag");
    assert_eq!(rubric_app::drawer::rows(&rt.state).iter().filter(|e| e.kind == "post").count(), 3);
    let _ = std::fs::remove_dir_all(dir);
}

/// The drawer's row titled `title`.
fn row_at(rt: &Runtime<State>, title: &str) -> usize {
    rubric_app::drawer::rows(&rt.state).iter().position(|e| e.title == title).unwrap_or_else(|| panic!("no row {title}"))
}

#[test]
fn a_tag_pressed_shows_only_its_posts_and_pressed_again_shows_all() {
    let (mut rt, _sent, dir, _) = tagged_site("s27-tag-filter");
    press_tags(&mut rt);
    let cooking = format!("drawer-row-{}", row_at(&rt, "Cooking"));
    let raising = format!("drawer-row-{}", row_at(&rt, "Raising kids"));
    let (x, y) = rt.find(&cooking).unwrap();
    tap(&mut rt, x, y);
    settle(&mut rt);
    assert!(rt.state.drawer.open, "a tag pressed keeps the drawer");
    assert_eq!(rt.state.drawer.tag.as_deref(), Some("cooking"));
    let posts: Vec<_> = rubric_app::drawer::rows(&rt.state).iter().filter(|e| e.kind == "post").map(|e| e.title.clone()).collect();
    assert_eq!(posts, ["First walk", "Second walk"]);
    rt.pointer_move(1000.0, 700.0);
    rt.frame(1.0 / 60.0);
    let fill = |key: &str| rt.elements().into_iter().find(|e| e.key.as_deref() == Some(key)).map(|e| e.fill).unwrap();
    let hover = rt.state.look.palette.hover;
    assert!(fill(&cooking) == hover && fill(&raising) != hover, "the pressed tag is told apart");

    let (x, y) = rt.find(&cooking).unwrap();
    tap(&mut rt, x, y);
    settle(&mut rt);
    assert_eq!(rt.state.drawer.tag, None);
    assert_eq!(rubric_app::drawer::rows(&rt.state).iter().filter(|e| e.kind == "post").count(), 3);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_site_with_no_tags_has_no_tags_group() {
    let (rt, dir, _) = drawer_open("s27-no-tags");
    assert!(rubric_app::drawer::rows(&rt.state).iter().all(|e| e.kind != "tag"));
    assert!(rt.find("drawer-tags-toggle").is_none());
    assert!(named(&rt, "New page").is_some(), "Pages keeps its + with no pages");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn renaming_a_tag_rewrites_it_in_every_post_that_has_it_and_in_the_header() {
    let (mut rt, sent, dir, files) = tagged_site("s27-tag-rename");
    press_tags(&mut rt);
    let (first, second, third) = (&files[2], &files[3], &files[4]);
    let third_before = std::fs::read_to_string(third).unwrap();
    let at = row_at(&rt, "Cooking");
    rt.update(move |s, tx| rubric_app::drawer::open_post_menu(s, at, tx));
    settle(&mut rt);
    assert_eq!(top(&rt).as_deref(), Some(rubric_app::drawer::TAG_MENU));
    rt.update(|s, tx| rubric_app::drawer::act(s, rubric_app::drawer::TAG_MENU, rubric_app::panel::Taken::Chose("rename".into()), tx));
    settle(&mut rt);
    assert_eq!(rt.state.drawer.renaming_uri.as_deref(), Some("tag:cooking"));
    rt.update(|s, tx| {
        s.drawer.rename_edit = rune::TextEdit::new("Baking");
        rubric_app::drawer::commit_rename(s, tx);
    });
    settle(&mut rt);

    // The open post (First walk) is saved; the other is rewritten on disk; the third is untouched.
    assert_eq!(std::fs::read_to_string(first).unwrap(), "---\ntitle: First walk\ntags: [Baking]\n---\n\nFirst body.\n");
    assert_eq!(std::fs::read_to_string(second).unwrap(), "---\n# kept\ntitle: Second walk\ntags: [Baking, Raising kids]\ndate: 2025-11-04\n---\n\nSecond body.\n");
    assert_eq!(std::fs::read_to_string(third).unwrap(), third_before);

    // The header: its links asked for, the tag's link moved and renamed, the rest kept in order.
    let frame = sent_method(&sent, "rubric/frame");
    answer(&mut rt, &frame, json!({ "uri": "", "page": [], "post": [], "links": [
        { "label": "Cooking", "url": "/tags/cooking/" }, { "label": "Posts", "url": "/posts/" },
    ] }));
    let edit = sent_method(&sent, "rubric/frameEdit");
    assert_eq!(edit["params"], json!({ "part": "header", "links": [
        { "label": "Baking", "url": "/tags/baking/" }, { "label": "Posts", "url": "/posts/" },
    ] }));
    let text = "::: header\n- [Baking](/tags/baking/)\n- [Posts](/posts/)\n:::\n";
    answer(&mut rt, &edit, json!({ "text": text }));
    assert_eq!(std::fs::read_to_string(dir.join("rubric.md")).unwrap(), text);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn an_open_rubric_md_takes_the_new_header_in_its_writing_and_its_file_is_untouched() {
    let (mut rt, sent, dir, _, _, _) = site_runtime("s27-open-rubric");
    let rubric = dir.join("rubric.md");
    let on_disk = "::: theme paper\n\n::: header\n- [Posts](/posts/)\n:::\n";
    std::fs::write(&rubric, on_disk).unwrap();
    let path = rubric.clone();
    rt.update(move |s, tx| assert!(rubric_app::state::switch_document(s, path, tx)));
    settle(&mut rt);
    while sent.try_recv().is_ok() {}

    rt.update(|s, _| rubric_app::links::queue(s, rubric_app::links::Op::Add { label: "About".into(), url: "/about/".into() }));
    let frame = sent_method(&sent, "rubric/frame");
    answer(&mut rt, &frame, json!({ "links": [{ "label": "Posts", "url": "/posts/" }] }));
    let edit = sent_method(&sent, "rubric/frameEdit");
    let next = "::: theme paper\n\n::: header\n- [Posts](/posts/)\n- [About](/about/)\n:::\n";
    answer(&mut rt, &edit, json!({ "text": next }));

    assert_eq!(rubric_app::state::full_text(&rt.state), next);
    assert_eq!(std::fs::read_to_string(&rubric).unwrap(), on_disk, "never written under the open document");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn new_page_makes_a_dateless_draft_under_pages_and_adds_it_to_the_header() {
    let (mut rt, sent, dir, home, first, second) = site_runtime("s27-new-page");
    cmd_key(&mut rt, 'o', false);
    settle(&mut rt);
    let req = sent_method(&sent, "rubric/pages");
    answer(&mut rt, &req, pages_reply(&home, &first, &second));
    settle(&mut rt);
    let (x, y) = named(&rt, "New page").unwrap();
    tap(&mut rt, x, y);
    settle(&mut rt);
    let page = dir.join("pages/untitled.md");
    assert_eq!(rt.state.path, page);
    let text = std::fs::read_to_string(&page).unwrap();
    assert!(text.contains("draft: true") && !text.contains("date:"), "{text:?}");
    assert!(!rt.state.drawer.open);

    let frame = sent_method(&sent, "rubric/frame");
    answer(&mut rt, &frame, json!({ "links": [{ "label": "Posts", "url": "/posts/" }] }));
    let edit = sent_method(&sent, "rubric/frameEdit");
    assert_eq!(edit["params"]["links"], json!([{ "label": "Posts", "url": "/posts/" }, { "label": "Untitled", "url": "/untitled/" }]));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_page_or_tag_row_keeps_its_height_when_its_menu_button_shows() {
    let (mut rt, _sent, dir, _) = tagged_site("s27-row-height");
    press_tags(&mut rt);
    for idx in [row_at(&rt, "About"), row_at(&rt, "Cooking")] {
        let key = format!("drawer-row-{idx}");
        let before = rect_of(&rt, &key);
        rt.update(move |s, _| s.drawer.hovered = Some(idx));
        settle(&mut rt);
        assert!(rt.find(&format!("drawer-more-{idx}")).is_some(), "row {idx} shows its menu button");
        assert_eq!(rect_of(&rt, &key)[3], before[3], "row {idx} keeps its height");
        rt.update(|s, _| s.drawer.hovered = None);
        settle(&mut rt);
    }
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_page_rename_that_fails_leaves_the_header_alone() {
    let (mut rt, sent, dir, files) = tagged_site("s27-rename-fails");
    let about = files[1].clone();
    let raw = "+++\ntitle = \"About\"\n+++\n\nMe.\n";
    std::fs::write(&about, raw).unwrap();
    while sent.try_recv().is_ok() {}
    let path = about.clone();
    rt.update(move |s, tx| assert!(!rubric_app::posts::rename_post(s, path, "Who", tx)));
    settle(&mut rt);
    assert_eq!(std::fs::read_to_string(&about).unwrap(), raw);
    assert!(std::iter::from_fn(|| sent.try_recv().ok()).all(|m| m["method"] != "rubric/frame"), "no header change asked for");
    let _ = std::fs::remove_dir_all(dir);
}

// The interface pass, sitting 2: Rubric as a document (Text and List), the header's links, the
// page's frame click and highlight, and Leave out by kind of page.

const S28_RUBRIC: &str = "::: theme paper\n\n# mine\n::: header\n- [Posts](/posts/)\n:::\n\n::: banner\nChristmas menus are up.\n:::\n\n::: comments\n";

/// `rubric/frame`'s answer for `S28_RUBRIC`: header (Stays off), banner and comments (no service)
/// on; a page part off; Date off. Comments shows on posts only.
fn s28_frame() -> Value {
    let every = json!(["home", "pages", "posts"]);
    let posts = json!(["posts"]);
    let part = |name: &str, label: &str, on: bool, writing: bool, settings: Value, lines: Option<(u32, u32)>, post: bool| {
        let kinds = if post { posts.clone() } else { every.clone() };
        let mut p = json!({ "name": name, "label": label, "on": on, "holdsWriting": writing, "settings": settings,
            "scope": kinds, "scopeDefault": kinds, "scopeAllowed": kinds });
        if let Some((l, c)) = lines {
            p["line"] = json!(l);
            if writing {
                p["close"] = json!(c);
            }
        }
        p
    };
    json!({
        "uri": "",
        "page": [
            part("header", "Header", true, true, json!([{ "name": "sticky", "type": "choice", "values": ["scrolls", "stays"], "default": "scrolls" }]), Some((3, 5)), false),
            part("banner", "Banner", true, true, json!([]), Some((7, 9)), false),
            part("sidebar", "Sidebar", false, true, json!([{ "name": "side", "type": "choice", "values": ["left", "right"], "default": "left" }]), None, false),
            part("breadcrumbs", "Breadcrumbs", false, false, json!([]), None, false),
        ],
        "post": [
            part("post-meta", "Date", false, false, json!([]), None, true),
            part("comments", "Comments", true, false, json!([{ "name": "service", "type": "text" }]), Some((11, 11)), true),
        ],
        "links": [{ "label": "Posts", "url": "/posts/" }],
    })
}

/// A site whose rubric.md is `S28_RUBRIC`, with Rubric opened from the first post in Text, its
/// frame answered.
fn s28_rubric(name: &str) -> (Runtime<State>, std::sync::mpsc::Receiver<Value>, PathBuf, PathBuf) {
    let (mut rt, sent, dir, home, first, second) = site_runtime(name);
    std::fs::write(dir.join("rubric.md"), S28_RUBRIC).unwrap();
    let about = dir.join("pages/about.md");
    std::fs::write(&about, "---\ntitle: About\n---\n\nMe.\n").unwrap();
    let mut reply = pages_reply(&home, &first, &second);
    reply["pages"].as_array_mut().unwrap().insert(1, json!({ "uri": rubric_app::state::file_uri(&about), "kind": "page", "title": "About", "draft": false }));
    reply["tags"] = json!([{ "name": "Cooking", "slug": "cooking", "count": 1 }]);
    rt.update(move |s, _| s.site_pages = rubric_app::state::SitePages::parse(&reply));
    cmd_key(&mut rt, 'l', true);
    settle(&mut rt);
    assert!(rubric_app::rubric::is_doc(&rt.state), "Ctrl+Shift+L opens Rubric");
    let req = sent_method(&sent, "rubric/frame");
    answer(&mut rt, &req, s28_frame());
    settle(&mut rt);
    (rt, sent, dir, first)
}

/// `s28_rubric`, switched to List.
fn s28_list(name: &str) -> (Runtime<State>, std::sync::mpsc::Receiver<Value>, PathBuf, PathBuf) {
    let (mut rt, sent, dir, first) = s28_rubric(name);
    click(&mut rt, "rubric-view-list");
    settle(&mut rt);
    assert!(rt.state.rubric.open, "List shows");
    (rt, sent, dir, first)
}

/// Whether the part whose checkbox is `key` (`rubric-check-<part>`) is on, as List draws it.
fn checked(rt: &Runtime<State>, key: &str) -> Option<bool> {
    rt.find(key)?;
    let name = key.strip_prefix("rubric-check-")?;
    rt.state.rubric.frame.as_ref()?.part(name).map(|p| p.on)
}

fn highlights(sent: &std::sync::mpsc::Receiver<Value>) -> Vec<Value> {
    sent.try_iter().filter(|m| m["method"] == "rubric/highlight").map(|m| m["params"]["part"].clone()).collect()
}

#[test]
fn rubric_is_a_document_in_the_writing_and_ctrl_shift_l_goes_back_to_the_post() {
    let (mut rt, _sent, dir, first) = s28_rubric("s28-open");
    assert_eq!(rt.state.path, dir.join("rubric.md"));
    assert_eq!(rt.state.edit.text, S28_RUBRIC, "every byte is in the writing");
    assert!(editor_focused(&rt));
    assert!(rt.find("rubric-head").is_some());
    assert!(rt.find("post-title").is_none() && rt.find("post-quiet").is_none(), "no title and no details");
    assert!(rt.find("rubric-check-header").is_none(), "Text, not List");
    // Each frame part's scope at its line's end; none on other lines.
    assert!(rt.find("rubric-scope-line-3").is_some() && rt.find("rubric-scope-line-11").is_some());
    assert!(rt.find("rubric-scope-line-4").is_none());
    cmd_key(&mut rt, 'l', true);
    settle(&mut rt);
    assert!(!rubric_app::rubric::is_doc(&rt.state));
    assert_eq!(rt.state.path, first);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_drawers_rubric_row_under_home_opens_it_and_its_foot_has_no_layout() {
    let (mut rt, _sent, dir, first) = s28_rubric("s28-drawer");
    cmd_key(&mut rt, 'l', true);
    settle(&mut rt);
    assert_eq!(rt.state.path, first);
    cmd_key(&mut rt, 'o', false);
    settle(&mut rt);
    let kinds: Vec<String> = rubric_app::drawer::rows(&rt.state).iter().map(|e| e.kind.clone()).collect();
    assert_eq!(&kinds[..2], ["rubric", "home"]);
    assert!(rt.find("drawer-layout").is_none());
    rt.update(|s, tx| rubric_app::drawer::open_row(s, 0, tx));
    settle(&mut rt);
    assert!(!rt.state.drawer.open);
    assert!(rubric_app::rubric::is_doc(&rt.state));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_list_toggle_changes_the_open_text_which_text_shows_and_saves_and_one_undo_restores() {
    let (mut rt, sent, dir, _) = s28_list("s28-on");
    let rubric = dir.join("rubric.md");
    click(&mut rt, "rubric-check-breadcrumbs");
    assert_eq!(checked(&rt, "rubric-check-breadcrumbs"), Some(true), "checked at once");
    let edit = sent_method(&sent, "rubric/frameEdit");
    assert_eq!(edit["params"], json!({ "part": "breadcrumbs", "on": true }));
    let next = format!("{S28_RUBRIC}\n::: breadcrumbs\n");
    answer(&mut rt, &edit, json!({ "text": next }));
    assert_eq!(rt.state.edit.text, next, "the open text changes");
    assert_eq!(std::fs::read_to_string(&rubric).unwrap(), S28_RUBRIC, "not yet on disk");
    let asked = sent_method(&sent, "rubric/frame");
    answer(&mut rt, &asked, s28_frame());
    for _ in 0..90 {
        rt.frame(1.0 / 60.0);
    }
    assert_eq!(std::fs::read_to_string(&rubric).unwrap(), next, "saved after the delay, as typing is");
    click(&mut rt, "rubric-view-text");
    settle(&mut rt);
    assert!(!rt.state.rubric.open);
    assert!(rt.find("editor").is_some(), "Text shows the changed text");
    rt.update(|s, _| s.edit.undo());
    assert_eq!(rt.state.edit.text, S28_RUBRIC, "one undo");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn changes_are_asked_one_at_a_time_in_order() {
    let (mut rt, sent, dir, _) = s28_list("s28-order");
    click(&mut rt, "rubric-check-breadcrumbs");
    click(&mut rt, "rubric-switch-header-stays");
    let msgs: Vec<Value> = std::iter::from_fn(|| sent.try_recv().ok()).filter(|m| m["method"] == "rubric/frameEdit").collect();
    assert_eq!(msgs.len(), 1, "the second waits for the first's answer");
    answer(&mut rt, &msgs[0], json!({ "text": S28_RUBRIC }));
    let second = sent_method(&sent, "rubric/frameEdit");
    assert_eq!(second["params"], json!({ "part": "header", "settings": { "sticky": "stays" } }));
    let header = rt.state.rubric.frame.as_ref().unwrap().part("header").unwrap().clone();
    assert_eq!(header.setting("sticky").and_then(rubric_app::rubric::Setting::current), Some("stays"), "the switch shows it at once");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_rows_scope_opens_its_list_and_a_kind_chosen_writes_on_with_the_list_kept_open() {
    let (mut rt, sent, dir, _) = s28_list("s28-scope");
    click(&mut rt, "rubric-scope-banner");
    assert_eq!(top(&rt).as_deref(), Some(rubric_app::rubric::SCOPE));
    // A post's part may show on posts only.
    rt.update(|s, tx| rubric_app::look::act(s, rubric_app::rubric::SCOPE, rubric_app::panel::Taken::Chose("home".into()), tx));
    let edit = sent_method(&sent, "rubric/frameEdit");
    assert_eq!(edit["params"], json!({ "part": "banner", "scope": ["home"] }));
    let next = S28_RUBRIC.replace("::: banner\n", "::: banner on=home\n");
    answer(&mut rt, &edit, json!({ "text": next }));
    assert_eq!(rt.state.edit.text, next);
    assert_eq!(top(&rt).as_deref(), Some(rubric_app::rubric::SCOPE), "the list stays open");
    let banner = rt.state.rubric.frame.as_ref().unwrap().part("banner").unwrap().clone();
    assert_eq!(banner.scope, ["home"]);
    rt.update(|s, _| s.edit.undo());
    assert_eq!(rt.state.edit.text, S28_RUBRIC, "one undo");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_rows_more_opens_the_parts_menu_as_tab_on_its_line_does() {
    let (mut rt, sent, dir, _) = s28_list("s28-more");
    while sent.try_recv().is_ok() {}
    click(&mut rt, "rubric-more-header");
    let part = sent_method(&sent, "rubric/part");
    assert_eq!(part["params"]["line"], json!(3));
    assert_eq!(rubric_app::draft::caret_line(&rt.state).0, 3);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_part_menu_of_a_frame_part_has_on_and_the_headers_has_position_and_contents() {
    let (mut rt, sent, dir, _) = s28_rubric("s28-menu");
    let header = 3;
    rt.update(move |s, _| {
        let at = rubric_app::position::line_range(&s.edit.text, header).start;
        s.edit.set_caret(at);
        rubric_app::state::moved(s);
    });
    while sent.try_recv().is_ok() {}
    press(&mut rt, Key::Tab);
    let part = sent_method(&sent, "rubric/part");
    answer(&mut rt, &part, json!({ "name": "header", "kind": "catalog", "place": "site", "uses": { "blocks": 1 },
        "settings": [{ "name": "sticky", "type": "choice", "values": ["scrolls", "stays"], "default": "scrolls" }], "look": [],
        "scope": { "value": ["home", "pages", "posts"], "default": ["home", "pages", "posts"], "allowed": ["home", "pages", "posts"] } }));
    let look = sent_method(&sent, "rubric/draft");
    answer(&mut rt, &look, json!({}));
    assert_eq!(top(&rt).as_deref(), Some(rubric_app::part::PART));
    let ids = rows(&rt);
    assert!(ids.contains(&"set:sticky".to_string()) && ids.contains(&"on".to_string()) && ids.contains(&"contents".to_string()));
    let labels: Vec<String> = rt.state.panels[0].rows.iter().filter_map(|r| match r {
        Row::Seg { label, .. } => Some(label.clone()),
        _ => None,
    }).collect();
    assert_eq!(labels, ["Position"], "sticky reads Position, once");
    // On: the kinds, and a kind chosen sets on on the line.
    rt.update(|s, tx| rubric_app::look::act(s, rubric_app::part::PART, rubric_app::panel::Taken::Chose("on".into()), tx));
    assert_eq!(top(&rt).as_deref(), Some(rubric_app::part::ON));
    rt.update(|s, tx| rubric_app::look::act(s, rubric_app::part::ON, rubric_app::panel::Taken::Chose("posts".into()), tx));
    let set = sent_method(&sent, "rubric/part");
    assert_eq!(set["params"]["set"], json!({ "name": "on", "value": "posts" }));
    answer(&mut rt, &set, json!({ "replace": "::: header on=posts" }));
    assert!(rt.state.edit.text.contains("::: header on=posts\n"));
    // Contents: the header's links, whose back returns to Text.
    rt.update(|s, tx| rubric_app::look::act(s, rubric_app::part::PART, rubric_app::panel::Taken::Chose("contents".into()), tx));
    settle(&mut rt);
    assert_eq!(rt.state.rubric.links_from, Some(rubric_app::rubric::View::Text));
    assert!(rt.find("rubric-links-title").is_some());
    click(&mut rt, "rubric-back");
    settle(&mut rt);
    assert!(rt.state.rubric.links_from.is_none() && !rt.state.rubric.open, "back to Text");
    let _ = std::fs::remove_dir_all(dir);
}

/// An edit answered and written, and the frame asked after it answered with `links`.
fn s28_written(rt: &mut Runtime<State>, sent: &std::sync::mpsc::Receiver<Value>, edit: &Value, links: Value) {
    answer(rt, edit, json!({ "text": S28_RUBRIC }));
    let asked = sent_method(sent, "rubric/frame");
    let mut frame = s28_frame();
    frame["links"] = links;
    answer(rt, &asked, frame);
}

#[test]
fn the_headers_links_are_taken_out_added_dragged_and_typed_in_one_place() {
    let (mut rt, sent, dir, _) = s28_list("s28-links");
    click(&mut rt, "rubric-open-header");
    assert_eq!(rt.state.rubric.links_from, Some(rubric_app::rubric::View::List));
    assert_eq!(text_of(&rt, "rubric-links-title").as_deref(), Some("Header"));
    // Not in it: Home, About and the tag, never Posts (in it already).
    let out: Vec<String> = rubric_app::rubric::not_in(&rubric_app::rubric::candidates(&rt.state), &rt.state.rubric.frame.as_ref().unwrap().links)
        .into_iter().map(|(l, _)| l.url).collect();
    assert_eq!(out, ["/", "/about/", "/tags/cooking/"]);

    press_named(&mut rt, "Add About");
    let edit = sent_method(&sent, "rubric/frameEdit");
    assert_eq!(edit["params"], json!({ "part": "header", "links": [{ "label": "Posts", "url": "/posts/" }, { "label": "About", "url": "/about/" }] }));
    answer(&mut rt, &edit, json!({ "text": S28_RUBRIC }));
    let asked = sent_method(&sent, "rubric/frame");

    // About dragged above Posts, before the frame is answered: the change waits for it.
    let (x, y) = rt.find("rubric-grip-1").unwrap();
    rt.pointer_move(x, y);
    rt.frame(1.0 / 60.0);
    rt.pointer_down(x, y);
    rt.frame(1.0 / 60.0);
    rt.pointer_move(x, y - rubric_app::rubric::ROW);
    rt.frame(1.0 / 60.0);
    assert_eq!(text_of(&rt, "rubric-link-label-0").as_deref(), Some("About"), "it moves while dragged");
    rt.pointer_up(x, y - rubric_app::rubric::ROW);
    rt.frame(1.0 / 60.0);
    assert!(std::iter::from_fn(|| sent.try_recv().ok()).all(|m| m["method"] != "rubric/frameEdit"));
    let mut frame = s28_frame();
    frame["links"] = json!([{ "label": "Posts", "url": "/posts/" }, { "label": "About", "url": "/about/" }]);
    answer(&mut rt, &asked, frame);
    assert_eq!(text_of(&rt, "rubric-link-label-0").as_deref(), Some("About"), "an answer older than the change does not undo it");
    let edit = sent_method(&sent, "rubric/frameEdit");
    assert_eq!(edit["params"]["links"], json!([{ "label": "About", "url": "/about/" }, { "label": "Posts", "url": "/posts/" }]));
    s28_written(&mut rt, &sent, &edit, json!([{ "label": "About", "url": "/about/" }, { "label": "Posts", "url": "/posts/" }]));

    press_named(&mut rt, "Take out Posts");
    let edit = sent_method(&sent, "rubric/frameEdit");
    assert_eq!(edit["params"]["links"], json!([{ "label": "About", "url": "/about/" }]));
    s28_written(&mut rt, &sent, &edit, json!([{ "label": "About", "url": "/about/" }]));

    press_named(&mut rt, "Address…");
    type_text(&mut rt, "Instagram");
    press(&mut rt, Key::Enter);
    type_text(&mut rt, "instagram.com/firstkitchen");
    press(&mut rt, Key::Enter);
    let edit = sent_method(&sent, "rubric/frameEdit");
    assert_eq!(edit["params"]["links"], json!([{ "label": "About", "url": "/about/" }, { "label": "Instagram", "url": "https://instagram.com/firstkitchen" }]));
    assert!(rt.state.rubric.address.is_none());

    // Esc goes back to List.
    press(&mut rt, Key::Escape);
    assert!(rt.state.rubric.links_from.is_none());
    assert!(rt.state.rubric.open);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_frame_click_in_the_page_moves_the_caret_in_text_and_lights_the_row_in_list() {
    let (mut rt, _sent, dir, _) = s28_rubric("s28-click");
    let uri = rubric_app::state::file_uri(&dir.join("rubric.md"));
    tell(&mut rt, Incoming::Notification { method: "rubric/clicked".into(), params: json!({ "uri": uri, "line": 11, "part": "comments" }) });
    rt.frame(1.0 / 60.0);
    assert_eq!(rubric_app::draft::caret_line(&rt.state).0, 11, "the caret goes to the part's line");
    assert_eq!(rt.state.edit.text, S28_RUBRIC, "the text is not touched");
    click(&mut rt, "rubric-view-list");
    settle(&mut rt);
    tell(&mut rt, Incoming::Notification { method: "rubric/clicked".into(), params: json!({ "uri": uri, "line": 7, "part": "banner" }) });
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.rubric.selected.as_deref(), Some("banner"), "its row is lit");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_page_outlines_the_part_under_the_caret_or_the_lit_row_and_nothing_after_leaving() {
    let (mut rt, sent, dir, _) = s28_rubric("s28-light");
    let banner = rubric_app::position::line_range(S28_RUBRIC, 8).start;
    rt.update(move |s, _| {
        s.edit.set_caret(banner);
        rubric_app::state::moved(s);
    });
    settle(&mut rt);
    assert_eq!(highlights(&sent).last(), Some(&json!("banner")));
    click(&mut rt, "rubric-view-list");
    settle(&mut rt);
    press(&mut rt, Key::Up);
    settle(&mut rt);
    assert_eq!(rt.state.rubric.selected.as_deref(), Some("header"));
    assert_eq!(highlights(&sent).last(), Some(&json!("header")));
    cmd_key(&mut rt, 'l', true);
    settle(&mut rt);
    assert_eq!(highlights(&sent).last(), Some(&Value::Null), "the outline goes with Rubric");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_outline_and_frame_clicks_pause_while_the_theme_picker_or_parts_is_over_rubric() {
    let (mut rt, sent, dir, _) = s28_list("s28-covered");
    let uri = rubric_app::state::file_uri(&dir.join("rubric.md"));
    rt.update(|s, _| s.rubric.selected = Some("banner".into()));
    settle(&mut rt);
    assert_eq!(highlights(&sent).last(), Some(&json!("banner")));
    for (open, close) in [
        (rubric_app::site_theme::open as fn(&mut State, &mut rune::Tx), rubric_app::site_theme::leave as fn(&mut State, &mut rune::Tx)),
        (rubric_app::parts::open, rubric_app::parts::leave),
    ] {
        rt.update(move |s, tx| open(s, tx));
        settle(&mut rt);
        assert!(rubric_app::rubric::is_doc(&rt.state), "Rubric stays the document under it");
        assert_eq!(highlights(&sent).last(), Some(&Value::Null), "the outline clears");
        // A click in the screen's page changes nothing under it.
        tell(&mut rt, Incoming::Notification { method: "rubric/clicked".into(), params: json!({ "uri": uri, "line": 3, "part": "header" }) });
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.rubric.selected.as_deref(), Some("banner"));
        rt.update(move |s, tx| close(s, tx));
        settle(&mut rt);
        assert_eq!(highlights(&sent).last(), Some(&json!("banner")), "and comes back");
    }
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn leave_out_lists_only_what_is_on_and_shows_on_a_post_and_writes_hide_with_the_rest_kept() {
    let (mut rt, sent, dir, first) = s28_rubric("s28-leave");
    cmd_key(&mut rt, 'l', true);
    settle(&mut rt);
    std::fs::write(&first, "---\n# kept\ntitle: First walk\ndate: 2026-06-12\n---\n\nFirst body.\n").unwrap();
    rt.update(|s, tx| { rubric_app::state::sync_from_disk(s, Some(tx)); });
    while sent.try_recv().is_ok() {}
    rt.update(|s, tx| rubric_app::post::open_panel(s, tx));
    let req = sent_method(&sent, "rubric/frame");
    let mut frame = s28_frame();
    // A banner on home only is not this post's to leave out.
    frame["page"][1]["scope"] = json!(["home"]);
    answer(&mut rt, &req, frame);
    assert!(rows(&rt).contains(&"leave".to_string()));
    rt.update(|s, tx| { s.panels[0].focus("leave"); rubric_app::look::act(s, rubric_app::post::PANEL, rubric_app::panel::Taken::Chose("leave".into()), tx); });
    assert_eq!(top(&rt).as_deref(), Some(rubric_app::post::LEAVE));
    assert_eq!(rows(&rt), ["header", "comments"]);
    settle(&mut rt);
    assert!(rt.find("panel-1").is_some() && rt.find("panel-back").is_some() && rt.find("panel-0").is_none());

    rt.update(|s, tx| rubric_app::look::act(s, rubric_app::post::LEAVE, rubric_app::panel::Taken::Chose("comments".into()), tx));
    rt.update(|s, _| assert!(rubric_app::state::save(s)));
    assert_eq!(std::fs::read_to_string(&first).unwrap(), "---\n# kept\ntitle: First walk\ndate: 2026-06-12\nhide: [comments]\n---\n\nFirst body.\n");
    rt.update(|s, tx| rubric_app::look::act(s, rubric_app::post::LEAVE, rubric_app::panel::Taken::Chose("comments".into()), tx));
    rt.update(|s, _| assert!(rubric_app::state::save(s)));
    assert_eq!(std::fs::read_to_string(&first).unwrap(), "---\n# kept\ntitle: First walk\ndate: 2026-06-12\n---\n\nFirst body.\n");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_page_that_is_not_a_post_leaves_out_only_what_shows_on_pages_and_with_nothing_on_has_no_row() {
    let (mut rt, sent, dir, _) = s28_rubric("s28-leave-page");
    cmd_key(&mut rt, 'l', true);
    settle(&mut rt);
    let about = dir.join("pages/about.md");
    let path = about.clone();
    rt.update(move |s, tx| assert!(rubric_app::state::switch_document(s, path, tx)));
    settle(&mut rt);
    while sent.try_recv().is_ok() {}
    rt.update(|s, tx| rubric_app::post::open_panel(s, tx));
    let req = sent_method(&sent, "rubric/frame");
    answer(&mut rt, &req, s28_frame());
    rt.update(|s, tx| rubric_app::look::act(s, rubric_app::post::PANEL, rubric_app::panel::Taken::Chose("leave".into()), tx));
    assert_eq!(rows(&rt), ["header", "banner"]);
    rt.update(|s, _| rubric_app::look::close_panels(s));

    let mut none_on = s28_frame();
    for g in ["page", "post"] {
        for p in none_on[g].as_array_mut().unwrap() {
            p["on"] = json!(false);
        }
    }
    rt.update(|s, _| s.rubric.frame = None);
    rt.update(|s, tx| rubric_app::post::open_panel(s, tx));
    let req = sent_method(&sent, "rubric/frame");
    answer(&mut rt, &req, none_on);
    assert!(!rows(&rt).contains(&"leave".to_string()));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_theme_picker_over_rubric_changes_its_open_text_and_not_the_file() {
    let (mut rt, sent, dir, _) = s28_rubric("s28-theme-open");
    let rubric = dir.join("rubric.md");
    while sent.try_recv().is_ok() {}
    rt.update(|s, tx| rubric_app::site_theme::open(s, tx));
    let list = sent_method(&sent, "rubric/themes");
    answer(&mut rt, &list, json!({ "themes": [{ "name": "paper" }, { "name": "lantern" }], "current": { "name": "paper" } }));
    rt.update(|s, tx| {
        s.site_theme.at = s.site_theme.rows.iter().position(|&i| s.site_theme.themes[i].name == "lantern");
        rubric_app::site_theme::choose(s, tx);
    });
    assert!(rt.state.edit.text.starts_with("::: theme lantern\n"));
    assert_eq!(std::fs::read_to_string(&rubric).unwrap(), S28_RUBRIC, "the file under it is not written");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn rubric_opened_from_page_only_brings_the_writing_and_page_only_returns_when_it_goes() {
    let (mut rt, _sent, dir, first) = s28_rubric("s28-page-only");
    cmd_key(&mut rt, 'l', true);
    settle(&mut rt);
    rt.update(|s, tx| rubric_app::toolbar::set_panes(s, rubric_app::toolbar::Panes::Page, tx));
    settle(&mut rt);
    assert!(rt.state.split <= 0.0);
    cmd_key(&mut rt, 'l', true);
    settle(&mut rt);
    assert!(rt.state.split > 0.0, "the writing shows");
    assert!(editor_focused(&rt));
    cmd_key(&mut rt, 'l', true);
    settle(&mut rt);
    assert!(rt.state.split <= 0.0, "page only again");
    assert_eq!(rt.state.path, first);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_change_the_server_refuses_says_rubric_not_saved_and_writes_nothing() {
    let (mut rt, sent, dir, _) = s28_list("s28-refused");
    click(&mut rt, "rubric-check-breadcrumbs");
    let edit = sent_method(&sent, "rubric/frameEdit");
    answer(&mut rt, &edit, json!({ "error": "no frame part" }));
    assert!(rt.state.flash.is_some());
    assert_eq!(rt.state.edit.text, S28_RUBRIC);
    assert_eq!(std::fs::read_to_string(dir.join("rubric.md")).unwrap(), S28_RUBRIC);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn rubric_holds_every_byte_and_saves_back_unchanged() {
    let (mut rt, _sent, dir, _) = s28_rubric("s7-whole");
    let rubric = dir.join("rubric.md");
    rt.update(|s, _| assert!(rubric_app::state::save(s)));
    assert_eq!(std::fs::read_to_string(&rubric).unwrap(), S28_RUBRIC, "saved back unchanged");
    let end = rt.state.edit.text.len();
    rt.update(move |s, _| s.edit.set_caret(end));
    type_text(&mut rt, "\n::: footer\n:::\n");
    rt.update(|s, _| assert!(rubric_app::state::save(s)));
    assert_eq!(std::fs::read_to_string(&rubric).unwrap(), format!("{S28_RUBRIC}\n::: footer\n:::\n"));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn rubric_mds_rescued_copy_opens_whole_and_saves_back_without_front_matter_added() {
    let (mut rt, _sent, dir, _) = s28_rubric("s7-rescue");
    let rubric = dir.join("rubric.md");
    let kept = rubric_app::state::unsaved_path(&rubric);
    std::fs::create_dir_all(kept.parent().unwrap()).unwrap();
    let rescued = format!("---\ntitle: Odd\n---\n{S28_RUBRIC}");
    std::fs::write(&kept, &rescued).unwrap();
    let k = kept.clone();
    rt.update(move |s, tx| {
        s.unsaved_kept = Some(k);
        assert!(rubric_app::state::open_unsaved_kept(s, tx));
    });
    settle(&mut rt);
    assert_eq!(rt.state.post, rubric_app::post::Post::Rubric);
    assert_eq!(rt.state.edit.text, rescued, "every byte is in the writing");
    assert!(rt.find("post-title").is_none() && rt.find("post-quiet").is_none(), "no title and no details");
    rt.update(|s, _| assert!(rubric_app::state::save(s)));
    assert_eq!(std::fs::read_to_string(&rubric).unwrap(), rescued);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn rubric_opened_at_a_line_far_down_brings_it_into_view() {
    let (mut rt, _sent, dir, _) = s28_rubric("s7-change-far");
    cmd_key(&mut rt, 'l', true);
    settle(&mut rt);
    let long = format!("{}{S28_RUBRIC}", "Words.\n\n".repeat(200));
    std::fs::write(dir.join("rubric.md"), &long).unwrap();
    rt.update(|s, tx| {
        assert!(rubric_app::state::open_rubric(s, Some(403), tx));
        assert!(s.reveal_caret, "the caret's line is brought into view");
    });
    settle(&mut rt);
    assert_eq!(rubric_app::draft::caret_line(&rt.state), (403, "::: header"));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn keeping_a_frame_part_in_rubric_md_opened_on_its_own_takes_the_whole_text_as_one_undo() {
    let (mut rt, sent, dir, _home, _first, _second) = site_runtime("s7-keep-direct");
    let rubric = dir.join("rubric.md");
    let before = "::: new: a big header\n:::\n\n::: header\n- [Posts](/posts/)\n:::\n";
    std::fs::write(&rubric, before).unwrap();
    let r = rubric.clone();
    rt.update(move |s, _| rubric_app::state::open_document(s, r, before.to_string()));
    settle(&mut rt);
    assert_ne!(rt.state.post, rubric_app::post::Post::Rubric, "not opened as Rubric");
    let end = rubric_app::position::line_range(&rt.state.edit.text, 0).end;
    rt.update(move |s, _| s.edit.set_caret(end));
    rt.update(|s, _| {
        rubric_app::state::moved(s);
    });
    while sent.try_recv().is_ok() {}
    press(&mut rt, Key::Tab);
    let look = drafts(&sent);
    answer(&mut rt, &look[0], json!({ "words": "a big header", "status": "ready", "name": "big-header", "drafter": "opus, low" }));
    press(&mut rt, Key::Enter);
    let keep = drafts(&sent);
    assert_eq!(keep[0]["params"]["action"].as_str(), Some("keep"));
    let after = "::: big-header\n- [Posts](/posts/)\n:::\n";
    answer(&mut rt, &keep[0], json!({ "text": after, "part": { "name": "big-header", "settings": [] } }));
    assert_eq!(rt.state.edit.text, after);
    rt.state.edit.undo();
    assert_eq!(rt.state.edit.text, before);
    let _ = std::fs::remove_dir_all(dir);
}

/// A site with a post open, a recorded server, and its own `sites.json`.
fn publish_runtime(name: &str, size: (f32, f32)) -> (Runtime<State>, std::sync::mpsc::Receiver<Value>, PathBuf, PathBuf) {
    let site = std::env::temp_dir().join(format!("rubric-app-publish-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&site);
    std::fs::create_dir_all(site.join("pages/posts")).unwrap();
    std::fs::write(site.join("rubric.md"), "").unwrap();
    std::fs::write(site.join("hugo.toml"), "baseURL = \"/\"\n").unwrap();
    let post = site.join("pages/posts/walk.md");
    std::fs::write(&post, "---\ntitle: Walk\n---\n\nBody.\n").unwrap();
    std::fs::write(site.join("pages/posts/coast.md"), "---\ntitle: Coast\n---\n\n::: a quote\n").unwrap();
    let (client, sent) = rubric_app::lsp::Client::recording();
    let mut s = State::open(post.clone(), std::fs::read_to_string(&post).unwrap());
    s.width = size.0;
    s.height = size.1;
    s.sites.config_dir = Some(site.join("config"));
    rubric_app::state::connected(&mut s, client);
    let mut rt = Runtime::with_text(s, rubric_app::view, size, Env::new(false, 1.0), rubric_app::fonts::text_system());
    rt.poll = Some(rubric_app::state::poll);
    rt.on_key = Some(rubric_app::editor::window_key);
    rt.frame(0.0);
    while sent.try_recv().is_ok() {}
    (rt, sent, site, post)
}

/// The requests sent for `method`, in order.
fn requests(sent: &std::sync::mpsc::Receiver<Value>, method: &str) -> Vec<Value> {
    sent.try_iter().filter(|m| m["method"] == method && m.get("id").is_some()).collect()
}

/// Opens Publish from the toolbar and answers its state.
fn open_publish(rt: &mut Runtime<State>, sent: &std::sync::mpsc::Receiver<Value>, state: Value) {
    click(rt, "toolbar-publish");
    assert!(rubric_app::publish::open(&rt.state));
    let asked = requests(sent, "rubric/publishState");
    assert_eq!(asked.len(), 1, "opening Publish asks for its state");
    answer(rt, &asked[0], state);
}

/// What the Publish window asks, as the main window would take it.
fn ask(rt: &mut Runtime<State>, a: rubric_app::publish::Ask) {
    rt.update(move |s, tx| rubric_app::publish::asked(s, a, tx));
    rt.frame(1.0 / 60.0);
}

#[test]
fn publish_saves_the_writing_before_it_asks_and_a_failed_save_asks_nothing() {
    let (mut rt, sent, site, post) = publish_runtime("save", (1000.0, 700.0));
    rt.ime(Ime::Commit("Typed. ".into()));
    rt.frame(1.0 / 60.0);
    open_publish(&mut rt, &sent, json!({ "address": null, "at": null, "problems": [] }));
    ask(&mut rt, rubric_app::publish::Ask::Publish);
    assert!(std::fs::read_to_string(&post).unwrap().contains("Typed. "), "saved before it is published");
    let asked = requests(&sent, "rubric/publish");
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0]["params"]["out"], json!(site.join("public").display().to_string()));
    assert!(rt.state.publish.running());
    std::fs::remove_dir_all(&site).unwrap();

    // A post in a site whose folder is gone cannot be saved: nothing is asked.
    let dir = std::env::temp_dir().join(format!("rubric-app-publish-nosave-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("pages")).unwrap();
    std::fs::write(dir.join("rubric.md"), "").unwrap();
    let mut s = State::open(dir.join("pages/missing/post.md"), "# Walk\n".into());
    s.width = 1000.0;
    s.height = 700.0;
    let (client, sent) = rubric_app::lsp::Client::recording();
    rubric_app::state::connected(&mut s, client);
    let mut rt = Runtime::with_text(s, rubric_app::view, (1000.0, 700.0), Env::new(false, 1.0), rubric_app::fonts::text_system());
    rt.frame(0.0);
    rt.ime(Ime::Commit("!".into()));
    rt.frame(1.0 / 60.0);
    click(&mut rt, "toolbar-publish");
    ask(&mut rt, rubric_app::publish::Ask::Publish);
    assert!(requests(&sent, "rubric/publish").is_empty(), "a failed save sends nothing");
    assert_eq!(rubric_app::state::save_state(&rt.state), rubric_app::state::SaveState::Failed);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn publish_opens_its_window_and_a_press_in_the_main_window_closes_it() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let (mut rt, sent, site, _post) = publish_runtime("window", (1000.0, 700.0));
    let opened = std::sync::Arc::new(AtomicUsize::new(0));
    let closed = std::sync::Arc::new(AtomicUsize::new(0));
    let (o, c) = (opened.clone(), closed.clone());
    rt.update(move |s, _| {
        s.publish.on_open = Some(Box::new(move |_| { o.fetch_add(1, Ordering::SeqCst); }));
        s.publish.on_close = Some(Box::new(move || { c.fetch_add(1, Ordering::SeqCst); }));
    });
    open_publish(&mut rt, &sent, json!({ "address": null, "at": null, "problems": [] }));
    assert_eq!(opened.load(Ordering::SeqCst), 1);
    assert!(rt.state.panels.is_empty(), "no panel in the writing");
    assert_eq!(rt.state.left_cover, 0.0, "the page keeps its place");
    click(&mut rt, "editor");
    assert!(!rubric_app::publish::open(&rt.state));
    assert_eq!(closed.load(Ordering::SeqCst), 1);
    std::fs::remove_dir_all(&site).unwrap();
}

#[test]
fn a_problem_row_opens_its_page_in_the_writing_and_change_opens_site_settings() {
    let (mut rt, sent, site, _post) = publish_runtime("outcomes", (1000.0, 700.0));
    let coast = site.join("pages/posts/coast.md");
    let coast_uri = rubric_app::state::file_uri(&coast);
    open_publish(&mut rt, &sent, json!({ "address": null, "at": null, "problems": [{ "uri": coast_uri, "title": "Coast" }] }));
    assert_eq!(rt.state.publish.problems.len(), 1);
    rt.update(|s, tx| rubric_app::rubric::open(s, tx));
    assert!(rubric_app::rubric::is_doc(&rt.state));
    ask(&mut rt, rubric_app::publish::Ask::Page(coast_uri.clone()));
    assert!(!rubric_app::publish::open(&rt.state));
    assert!(!rubric_app::rubric::is_doc(&rt.state), "the page takes Rubric's place");
    assert_eq!(rt.state.path, coast);

    click(&mut rt, "toolbar-publish");
    ask(&mut rt, rubric_app::publish::Ask::Change);
    assert!(!rubric_app::publish::open(&rt.state));
    assert!(rt.state.site_settings.open);
    std::fs::remove_dir_all(&site).unwrap();
}

#[test]
fn the_servers_answers_become_the_windows_outcome() {
    use rubric_app::publish::Outcome;
    let (mut rt, sent, site, _post) = publish_runtime("answers", (1000.0, 700.0));
    open_publish(&mut rt, &sent, json!({ "address": "https://example.org/", "at": null, "problems": [] }));
    for (answer_with, want) in [
        (json!({ "error": "Hugo could not build it: ERROR render failed: boom" }), Outcome::Failed("Boom".into())),
        (json!({ "error": "not empty and not built by Rubric: /x", "refused": true }), Outcome::Refused),
        (json!({ "out": "/x", "at": "2026-12-01T10:00:00.000Z", "problems": [] }), Outcome::Done),
    ] {
        ask(&mut rt, rubric_app::publish::Ask::Publish);
        let asked = requests(&sent, "rubric/publish");
        answer(&mut rt, &asked[0], answer_with);
        assert_eq!(rt.state.publish.outcome, want);
        assert!(!rt.state.publish.running());
    }
    assert_eq!(rt.state.publish.at.as_deref(), Some("2026-12-01T10:00:00.000Z"));
    std::fs::remove_dir_all(&site).unwrap();
}

/// The Publish window alone, showing `snap`, with what it asks collected.
fn publish_window(snap: rubric_app::publish::Snapshot) -> (Runtime<rubric_app::publish::PublishWindow>, std::sync::mpsc::Receiver<rubric_app::publish::Ask>) {
    let (to, asked) = std::sync::mpsc::channel();
    let mut w = rubric_app::publish::PublishWindow::default();
    w.apply(snap);
    w.to_main = Some(Box::new(move |a| { let _ = to.send(a); }));
    let size = (rubric_app::publish::WINDOW_WIDTH, rubric_app::publish::WINDOW_HEIGHT);
    let mut rt = Runtime::with_text(w, rubric_app::publish::view, size, Env::new(false, 1.0), rubric_app::fonts::text_system());
    rt.on_key = Some(rubric_app::publish::key);
    rt.frame(0.0);
    (rt, asked)
}

fn press_in<T: 'static>(rt: &mut Runtime<T>, key: &str) {
    let (x, y) = rt.find(key).unwrap_or_else(|| panic!("{key} is drawn"));
    rt.pointer_move(x, y);
    rt.frame(1.0 / 60.0);
    rt.pointer_down(x, y);
    rt.frame(1.0 / 60.0);
    rt.pointer_up(x, y);
    rt.frame(1.0 / 60.0);
}

fn labeled<T: 'static>(rt: &Runtime<T>, name: &str) -> bool {
    rt.elements().into_iter().any(|e| e.role == "button" && e.label.as_deref() == Some(name))
}

#[test]
fn the_window_asks_to_publish_offers_retry_and_change_and_opens_a_problem_page() {
    use rubric_app::publish::{Ask, Outcome, Problem, Snapshot};
    let folder = std::path::PathBuf::from("/x/site/public");
    let (mut rt, asked) = publish_window(Snapshot { folder: Some(folder.clone()), problems: vec![Problem { uri: "file:///x/coast.md".into(), title: "Coast".into() }], ..Snapshot::default() });
    press_in(&mut rt, "publish-go");
    assert_eq!(asked.try_recv().ok(), Some(Ask::Publish));
    press_in(&mut rt, "publish-page:file:///x/coast.md");
    assert_eq!(asked.try_recv().ok(), Some(Ask::Page("file:///x/coast.md".into())));
    // Return publishes too.
    rt.key(KeyEvent { key: Key::Enter, mods: Mods::default() });
    rt.frame(1.0 / 60.0);
    assert_eq!(asked.try_recv().ok(), Some(Ask::Publish));
    press_in(&mut rt, "publish-change");
    assert_eq!(asked.try_recv().ok(), Some(Ask::Change));

    rt.update(|w, _| w.apply(Snapshot { outcome: Outcome::Failed("Boom".into()), folder: Some(folder.clone()), ..Snapshot::default() }));
    rt.frame(1.0 / 60.0);
    assert!(labeled(&rt, "Retry"));
    assert!(!labeled(&rt, "Open"), "nothing to open after a failure");

    rt.update(|w, _| w.apply(Snapshot { outcome: Outcome::Refused, folder: Some(folder.clone()), ..Snapshot::default() }));
    rt.frame(1.0 / 60.0);
    assert!(labeled(&rt, "Change…"));

    rt.update(|w, _| w.apply(Snapshot { outcome: Outcome::Done, folder: Some(folder.clone()), ..Snapshot::default() }));
    rt.frame(1.0 / 60.0);
    press_in(&mut rt, "publish-open-folder");
    assert_eq!(asked.try_recv().ok(), Some(Ask::OpenFolder));

    rt.update(|w, _| w.apply(Snapshot { running: true, folder: Some(folder), ..Snapshot::default() }));
    rt.frame(1.0 / 60.0);
    press_in(&mut rt, "publish-go");
    assert!(asked.try_recv().is_err(), "a run going takes no second press");
}

#[test]
fn the_open_draft_is_left_out_until_included_and_either_way_the_counts_are_asked_again() {
    let (mut rt, sent, site, _post) = publish_runtime("include", (1000.0, 700.0));
    rt.update(|s, _| {
        s.post.front_matter_mut().unwrap().set_draft(true);
        rubric_app::state::details_changed_quiet(s);
    });
    open_publish(&mut rt, &sent, json!({ "address": null, "at": null, "problems": [], "posts": 1, "pages": 0, "drafts": 1 }));
    let snap = rubric_app::publish::snapshot(&rt.state);
    assert_eq!(snap.draft.as_deref(), Some("Walk"));
    assert!(!snap.include, "left out to start");
    assert_eq!(snap.counts.map(|c| c.drafts), Some(1));

    ask(&mut rt, rubric_app::publish::Ask::Include(true));
    let asked = requests(&sent, "rubric/publishState");
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0]["params"]["include"], json!(rt.state.uri));
    answer(&mut rt, &asked[0], json!({ "address": null, "at": null, "problems": [], "posts": 2, "pages": 0, "drafts": 0 }));
    let snap = rubric_app::publish::snapshot(&rt.state);
    assert!(snap.include);
    assert_eq!(snap.counts.map(|c| (c.posts, c.drafts)), Some((2, 0)));

    ask(&mut rt, rubric_app::publish::Ask::Include(false));
    let asked = requests(&sent, "rubric/publishState");
    assert!(asked[0]["params"].get("include").is_none());
    std::fs::remove_dir_all(&site).unwrap();
}

#[test]
fn the_windows_draft_row_asks_to_include_it_and_names_what_goes() {
    use rubric_app::publish::{Ask, Counts, Snapshot};
    let (mut rt, asked) = publish_window(Snapshot { folder: Some("/x/site/public".into()), draft: Some("Walk".into()), counts: Some(Counts { posts: 11, pages: 3, drafts: 2 }), ..Snapshot::default() });
    press_in(&mut rt, "publish-draft-include");
    assert_eq!(asked.try_recv().ok(), Some(Ask::Include(true)));
    assert_eq!(text_in(&rt, "publish-going").as_deref(), Some(rubric_app::publish::going(&Counts { posts: 11, pages: 3, drafts: 2 }).as_str()));
    assert!(rt.find("publish-left-out").is_some());
    // Not a draft: no row for it; no drafts left: no line for them.
    rt.update(|w, _| w.apply(Snapshot { counts: Some(Counts { posts: 1, pages: 0, drafts: 0 }), ..Snapshot::default() }));
    rt.frame(1.0 / 60.0);
    assert!(rt.find("publish-draft-include").is_none() && rt.find("publish-left-out").is_none());
}

/// The words of the text element keyed `key`.
fn text_in<T: 'static>(rt: &Runtime<T>, key: &str) -> Option<String> {
    rt.elements().into_iter().find(|e| e.key.as_deref() == Some(key)).and_then(|e| e.text)
}

#[test]
fn with_an_open_draft_and_many_problems_publish_stays_whole_in_the_window_and_the_rows_scroll() {
    use rubric_app::publish::{Counts, Problem, Snapshot, WINDOW_HEIGHT};
    let problems = (0..6).map(|i| Problem { uri: format!("file:///x/p{i}.md"), title: format!("Page {i}") }).collect();
    let (rt, _) = publish_window(Snapshot {
        folder: Some("/x/site/public".into()),
        draft: Some("Walk".into()),
        counts: Some(Counts { posts: 11, pages: 3, drafts: 2 }),
        problems,
        at: Some("2026-12-01T14:02:00.000Z".into()),
        ..Snapshot::default()
    });
    let rect = |k: &str| rt.elements().into_iter().find(|e| e.key.as_deref() == Some(k)).unwrap_or_else(|| panic!("no {k}")).rect;
    let go = rect("publish-go");
    let foot = rect("publish-foot");
    assert!(go[1] + go[3] <= WINDOW_HEIGHT && foot[1] + foot[3] <= WINDOW_HEIGHT + 0.5, "Publish in the window: {go:?} {foot:?}");
    let scroll = rect("publish-scroll");
    assert!(rect("publish-body")[3] > scroll[3], "the rows are taller than their room, so they scroll");
    assert!(scroll[1] + scroll[3] <= foot[1] + 0.5, "the rows end above the foot");
}

#[test]
fn a_custom_folder_can_be_set_back_to_the_sites_public_folder() {
    let (mut rt, _sent, site, _post) = publish_runtime("back-to-public", (1000.0, 700.0));
    let save = |folder: std::path::PathBuf| move |s: &mut State, tx: &mut rune::Tx| {
        rubric_app::settings::open_site_settings(s, tx);
        let (name, address) = (s.site_settings.last_name.clone(), s.site_settings.last_address.clone());
        rubric_app::settings::site_asked(s, rubric_app::site_window::Ask::Save { name, address, folder: Some(folder) }, tx);
    };
    let custom = site.join("elsewhere");
    let public = rubric_app::posts::site_root(&rt.state).unwrap().join("public");
    rt.update(save(custom.clone()));
    assert_eq!(rubric_app::publish::folder(&rt.state), Some(custom));
    rt.update(save(public.clone()));
    assert_eq!(rubric_app::publish::folder(&rt.state), Some(public));
    std::fs::remove_dir_all(&site).unwrap();
}

#[test]
fn publish_to_vercel_waits_for_a_token_sends_the_target_keeps_its_own_time_and_is_forgotten_for_another_site() {
    use rubric_app::publish::{Ask, Outcome, Target};
    let (mut rt, sent, site, _post) = publish_runtime("vercel", (1000.0, 700.0));
    let vercel = |ready: bool| json!({ "address": null, "at": null, "problems": [], "vercel": { "ready": ready, "project": "walk", "url": null, "at": null } });
    open_publish(&mut rt, &sent, vercel(false));
    assert!(!rt.state.publish.vercel_ready);
    assert_eq!(rt.state.publish.vercel_project.as_deref(), Some("walk"));

    ask(&mut rt, Ask::Target(Target::Vercel));
    ask(&mut rt, Ask::Publish);
    assert!(requests(&sent, "rubric/publish").is_empty(), "no token, nothing sent");
    assert!(!rt.state.publish.running());

    ask(&mut rt, Ask::Include(false));
    answer(&mut rt, &requests(&sent, "rubric/publishState")[0], vercel(true));
    ask(&mut rt, Ask::Publish);
    let asked = requests(&sent, "rubric/publish");
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0]["params"], json!({ "target": "vercel" }));
    // While it runs, the target stays.
    ask(&mut rt, Ask::Target(Target::Folder));
    assert_eq!(rt.state.publish.target, Target::Vercel);
    answer(&mut rt, &asked[0], json!({ "at": "2026-12-04T10:00:00.000Z", "url": "https://walk.vercel.app", "project": "walk", "problems": [] }));
    assert_eq!(rt.state.publish.outcome, Outcome::Done);
    assert_eq!(rt.state.publish.vercel_url.as_deref(), Some("https://walk.vercel.app"));
    assert_eq!(rt.state.publish.vercel_at.as_deref(), Some("2026-12-04T10:00:00.000Z"));
    assert_eq!(rt.state.publish.at, None, "the folder's time is the folder's");

    // Back to the folder: the outcome was Vercel's, and the folder is asked for.
    ask(&mut rt, Ask::Target(Target::Folder));
    assert_eq!(rt.state.publish.outcome, Outcome::None);
    while sent.try_recv().is_ok() {}
    ask(&mut rt, Ask::Publish);
    assert!(requests(&sent, "rubric/publish")[0]["params"].get("out").is_some());

    rt.update(|s, _| rubric_app::publish::reset(s));
    let p = &rt.state.publish;
    assert_eq!(p.target, Target::Folder);
    assert!(!p.vercel_ready && p.vercel_project.is_none() && p.vercel_url.is_none() && p.vercel_at.is_none());
    std::fs::remove_dir_all(&site).unwrap();
}

#[test]
fn the_window_switches_to_vercel_takes_no_publish_without_a_token_and_opens_the_address() {
    use rubric_app::publish::{Ask, Outcome, Snapshot, Target};
    let folder = Some(std::path::PathBuf::from("/x/site/public"));
    let (mut rt, asked) = publish_window(Snapshot { folder: folder.clone(), vercel_project: Some("walk".into()), ..Snapshot::default() });
    press_in(&mut rt, "publish-target");
    press_in(&mut rt, "publish-target-vercel");
    assert_eq!(asked.try_recv().ok(), Some(Ask::Target(Target::Vercel)));
    assert!(rt.find("publish-menu").is_none(), "choosing closes the menu");

    let vercel = Snapshot { folder: folder.clone(), target: Target::Vercel, vercel_project: Some("walk".into()), ..Snapshot::default() };
    rt.update({ let v = vercel.clone(); move |w, _| w.apply(v) });
    rt.frame(1.0 / 60.0);
    press_in(&mut rt, "publish-go");
    rt.key(KeyEvent { key: Key::Enter, mods: Mods::default() });
    rt.frame(1.0 / 60.0);
    assert!(asked.try_recv().is_err(), "no token: neither the button nor Return publishes");
    assert!(rt.find("publish-change").is_none() && rt.find("publish-open-url").is_none());

    rt.update({ let v = vercel.clone(); move |w, _| w.apply(Snapshot { vercel_ready: true, ..v }) });
    rt.frame(1.0 / 60.0);
    assert!(rt.find("publish-open-url").is_none(), "nothing to open before a deploy");
    rt.key(KeyEvent { key: Key::Enter, mods: Mods::default() });
    rt.frame(1.0 / 60.0);
    assert_eq!(asked.try_recv().ok(), Some(Ask::Publish));

    rt.update({ let v = vercel.clone(); move |w, _| w.apply(Snapshot { vercel_ready: true, outcome: Outcome::Done, vercel_url: Some("https://walk.vercel.app".into()), ..v }) });
    rt.frame(1.0 / 60.0);
    press_in(&mut rt, "publish-open-url");
    assert_eq!(asked.try_recv().ok(), Some(Ask::OpenUrl));

    rt.update(move |w, _| w.apply(Snapshot { vercel_ready: true, running: true, ..vercel }));
    rt.frame(1.0 / 60.0);
    press_in(&mut rt, "publish-target");
    assert!(rt.find("publish-menu").is_none(), "no menu while a publish runs");
    assert!(asked.try_recv().is_err());
}

#[test]
fn the_destination_menu_takes_arrows_return_and_escape_and_an_unconfigured_host_cannot_publish() {
    use rubric_app::publish::{Ask, Snapshot, Target};
    let key = |rt: &mut Runtime<rubric_app::publish::PublishWindow>, k: Key| {
        rt.key(KeyEvent { key: k, mods: Mods::default() });
        rt.frame(1.0 / 60.0);
    };
    let (mut rt, asked) = publish_window(Snapshot { folder: Some("/x/site/public".into()), ..Snapshot::default() });
    let closed = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let c = closed.clone();
    rt.update(move |w, _| w.on_hidden = Some(Box::new(move || c.store(true, std::sync::atomic::Ordering::SeqCst))));

    // Escape closes the menu, not the window.
    press_in(&mut rt, "publish-target");
    assert!(rt.find("publish-menu").is_some());
    key(&mut rt, Key::Escape);
    assert!(rt.find("publish-menu").is_none());
    assert!(!closed.load(std::sync::atomic::Ordering::SeqCst));
    assert!(asked.try_recv().is_err());

    // A press outside it closes it too, choosing nothing.
    press_in(&mut rt, "publish-target");
    rt.pointer_move(30.0, 300.0);
    rt.frame(1.0 / 60.0);
    rt.pointer_down(30.0, 300.0);
    rt.frame(1.0 / 60.0);
    rt.pointer_up(30.0, 300.0);
    rt.frame(1.0 / 60.0);
    assert!(rt.find("publish-menu").is_none());
    assert!(asked.try_recv().is_err());

    // Down twice from Folder and Return: Cloudflare, chosen at once.
    press_in(&mut rt, "publish-target");
    key(&mut rt, Key::Down);
    key(&mut rt, Key::Down);
    key(&mut rt, Key::Up);
    key(&mut rt, Key::Down);
    key(&mut rt, Key::Enter);
    assert_eq!(asked.try_recv().ok(), Some(Ask::Target(Target::Cloudflare)));
    assert!(rt.find("publish-menu").is_none());
    assert_eq!(rt.state.shown.target, Target::Cloudflare);
    assert!(rt.find("publish-unconfigured").is_some() && rt.find("publish-change").is_none());

    // Not configured: neither the button nor Return publishes.
    press_in(&mut rt, "publish-go");
    key(&mut rt, Key::Enter);
    assert!(asked.try_recv().is_err());

    // The last row is reachable from the keys: the menu scrolls to it.
    press_in(&mut rt, "publish-target");
    for _ in 0..Target::ALL.len() {
        key(&mut rt, Key::Down);
    }
    key(&mut rt, Key::Enter);
    assert_eq!(asked.try_recv().ok(), Some(Ask::Target(Target::Custom)));

    // A publish starting closes an open menu.
    rt.update(|w, _| w.apply(Snapshot { target: Target::Folder, ..Snapshot::default() }));
    press_in(&mut rt, "publish-target");
    rt.update(|w, _| w.apply(Snapshot { running: true, ..Snapshot::default() }));
    rt.frame(1.0 / 60.0);
    assert!(rt.find("publish-menu").is_none());
}

#[test]
fn the_destination_menu_stays_in_the_window_and_scrolls() {
    use rubric_app::publish::{Snapshot, WINDOW_HEIGHT, WINDOW_WIDTH};
    let (mut rt, _) = publish_window(Snapshot { folder: Some("/x/site/public".into()), ..Snapshot::default() });
    press_in(&mut rt, "publish-target");
    let rect = |k: &str| rt.elements().into_iter().find(|e| e.key.as_deref() == Some(k)).unwrap_or_else(|| panic!("no {k}")).rect;
    let menu = rect("publish-menu");
    assert!(menu[0] + menu[2] <= WINDOW_WIDTH && menu[1] + menu[3] <= WINDOW_HEIGHT, "{menu:?}");
    assert!(menu[1] >= rect("publish-target")[1] + rect("publish-target")[3], "under its button");
    assert!(rt.find("publish-target-custom").map_or(true, |(_, y)| y > menu[1] + menu[3]), "the last rows are scrolled to");
}

#[test]
fn with_an_open_draft_and_no_problems_publish_fits_without_scrolling() {
    use rubric_app::publish::{Counts, Snapshot};
    let (rt, _) = publish_window(Snapshot {
        folder: Some("/x/site/public".into()),
        draft: Some("Walk".into()),
        counts: Some(Counts { posts: 11, pages: 3, drafts: 2 }),
        at: Some("2026-12-01T14:02:00.000Z".into()),
        ..Snapshot::default()
    });
    let rect = |k: &str| rt.elements().into_iter().find(|e| e.key.as_deref() == Some(k)).unwrap_or_else(|| panic!("no {k}")).rect;
    assert!(rect("publish-body")[3] <= rect("publish-scroll")[3] + 0.5, "To, Draft, With it and Last fit");
}

#[test]
fn esc_closes_the_publish_window_and_says_so() {
    use rubric_app::publish::Snapshot;
    let (mut rt, asked) = publish_window(Snapshot { folder: Some("/x/site/public".into()), ..Snapshot::default() });
    let hidden = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let h = hidden.clone();
    rt.update(move |w, _| w.on_hidden = Some(Box::new(move || h.store(true, std::sync::atomic::Ordering::SeqCst))));
    rt.key(KeyEvent { key: Key::Escape, mods: Mods::default() });
    rt.frame(1.0 / 60.0);
    assert!(hidden.load(std::sync::atomic::Ordering::SeqCst));
    assert!(asked.try_recv().is_err());
}

#[test]
fn a_folder_kept_in_site_settings_is_the_one_published_to() {
    let (mut rt, sent, site, _post) = publish_runtime("typed", (1000.0, 700.0));
    let kept = site.join("kept-out");
    rt.update({
        let kept = kept.clone();
        move |s, tx| {
            rubric_app::settings::open_site_settings(s, tx);
            let (name, address) = (s.site_settings.last_name.clone(), s.site_settings.last_address.clone());
            rubric_app::settings::site_asked(s, rubric_app::site_window::Ask::Save { name, address, folder: Some(kept) }, tx);
        }
    });
    open_publish(&mut rt, &sent, json!({ "address": null, "at": null, "problems": [] }));
    ask(&mut rt, rubric_app::publish::Ask::Publish);
    let asked = requests(&sent, "rubric/publish");
    assert_eq!(asked[0]["params"]["out"], json!(kept.display().to_string()));
    std::fs::remove_dir_all(&site).unwrap();
}

#[test]
fn at_the_narrow_width_publish_is_a_row_in_view() {
    let (mut rt, sent, site, _post) = publish_runtime("narrow", (700.0, 700.0));
    assert!(rt.find("toolbar-publish").is_none());
    click(&mut rt, "toolbar-view");
    click(&mut rt, "row-view-publish");
    assert!(rubric_app::publish::open(&rt.state));
    assert!(rt.state.panels.is_empty(), "View closes behind it");
    assert_eq!(requests(&sent, "rubric/publishState").len(), 1);
    std::fs::remove_dir_all(&site).unwrap();
}

#[test]
fn with_no_site_open_publish_does_nothing() {
    let mut rt = runtime("# Walk\n", 0);
    let (client, sent) = rubric_app::lsp::Client::recording();
    rubric_app::state::connected(&mut rt.state, client);
    while sent.try_recv().is_ok() {}
    click(&mut rt, "toolbar-publish");
    assert!(!rubric_app::publish::open(&rt.state));
    assert!(requests(&sent, "rubric/publishState").is_empty());
}

#[test]
fn publish_dot_shows_on_toolbar_and_in_window_when_changes_are_unpublished() {
    use rubric_app::publish::{Snapshot, Target};
    let (mut rt, _sent, site, _post) = publish_runtime("unpublished-dot", (1000.0, 700.0));
    assert!(rt.find("toolbar-publish-changed").is_none(), "never published: quiet toolbar");

    // Server notifies site was published to Vercel and has changes since.
    tell(&mut rt, Incoming::Notification {
        method: "rubric/publishStatus".into(),
        params: json!({
            "at": null,
            "changed": false,
            "vercel": { "at": "2026-12-04T14:00:00Z", "changed": true }
        }),
    });
    assert!(rt.find("toolbar-publish-changed").is_some(), "unpublished changes light the toolbar dot");

    // Server notifies site is up to date again.
    tell(&mut rt, Incoming::Notification {
        method: "rubric/publishStatus".into(),
        params: json!({
            "at": null,
            "changed": false,
            "vercel": { "at": "2026-12-04T14:05:00Z", "changed": false }
        }),
    });
    assert!(rt.find("toolbar-publish-changed").is_none(), "up to date hides the toolbar dot");

    // Typing an unsaved edit in a non-draft post lights the dot immediately.
    rt.update(|s, _| {
        s.edit.insert("More.");
    });
    rt.frame(1.0 / 60.0);
    assert!(rt.find("toolbar-publish-changed").is_some(), "unsaved edit in published site lights the dot");

    // Publish window footer shows the unpublished-changes indicator when idle and dirty.
    let (win, _asked) = publish_window(Snapshot {
        target: Target::Vercel,
        vercel_ready: true,
        vercel_url: Some("https://first-kitchen.vercel.app".into()),
        vercel_at: Some("2026-12-04T14:00:00Z".into()),
        vercel_changed: true,
        ..Snapshot::default()
    });
    assert!(win.find("publish-changes-dot").is_some(), "modal shows unpublished changes indicator");
    std::fs::remove_dir_all(&site).unwrap();
}

#[test]
fn saving_a_published_post_tells_the_server_and_keeps_the_dot_until_it_answers() {
    let (mut rt, sent, site, _post) = publish_runtime("save-dot", (1000.0, 700.0));
    let status = |changed: bool| Incoming::Notification {
        method: "rubric/publishStatus".into(),
        params: json!({ "at": null, "changed": false, "vercel": { "at": "2026-12-04T14:00:00Z", "changed": changed } }),
    };
    tell(&mut rt, status(false));
    rt.ime(Ime::Commit("More. ".into()));
    rt.frame(1.0 / 60.0);
    assert!(rt.find("toolbar-publish-changed").is_some());
    while sent.try_recv().is_ok() {}

    // Saved: the edits are on disk, the server is told, and the dot holds until it answers.
    rt.update(|s, _| assert!(rubric_app::state::save(s)));
    rt.frame(1.0 / 60.0);
    assert!(rubric_app::state::clean(&rt.state));
    let saves: Vec<Value> = sent.try_iter().filter(|m| m["method"] == "textDocument/didSave").collect();
    assert_eq!(saves.len(), 1, "one didSave");
    assert_eq!(saves[0]["params"]["textDocument"]["uri"].as_str(), Some(rt.state.uri.as_str()));
    assert!(rt.find("toolbar-publish-changed").is_some(), "no gap between the save and the server's answer");

    // The server's answer decides, both ways.
    tell(&mut rt, status(true));
    assert!(rt.find("toolbar-publish-changed").is_some());
    tell(&mut rt, status(false));
    assert!(rt.find("toolbar-publish-changed").is_none(), "an answer that the site is up to date clears it");

    // A save with nothing new holds nothing.
    rt.update(|s, _| assert!(rubric_app::state::save(s)));
    rt.frame(1.0 / 60.0);
    assert!(rt.find("toolbar-publish-changed").is_none());
    std::fs::remove_dir_all(&site).unwrap();
}

#[test]
fn the_publish_button_checks_its_globe_only_after_a_publish_in_this_run() {
    let (mut rt, sent, site, _post) = publish_runtime("globe", (1000.0, 700.0));
    assert!(rt.find("toolbar-publish-globe").is_some(), "never published");

    // Published before this run, nothing new: the plain globe still.
    tell(&mut rt, Incoming::Notification {
        method: "rubric/publishStatus".into(),
        params: json!({ "at": "2026-12-01T10:00:00Z", "changed": false, "vercel": { "at": null, "changed": false } }),
    });
    assert!(rt.find("toolbar-publish-globe").is_some());
    assert!(rt.find("toolbar-publish-published").is_none());

    // Published now: checked, until there are changes again.
    open_publish(&mut rt, &sent, json!({ "address": null, "at": "2026-12-01T10:00:00Z", "problems": [] }));
    ask(&mut rt, rubric_app::publish::Ask::Publish);
    let asked = requests(&sent, "rubric/publish");
    answer(&mut rt, &asked[0], json!({ "out": site.join("public").display().to_string(), "at": "2026-12-04T15:00:00Z", "problems": [] }));
    assert!(rt.find("toolbar-publish-published").is_some());
    rt.ime(Ime::Commit("More. ".into()));
    rt.frame(1.0 / 60.0);
    assert!(rt.find("toolbar-publish-changed").is_some());
    assert!(rt.find("toolbar-publish-published").is_none());
    std::fs::remove_dir_all(&site).unwrap();
}

#[test]
fn saving_a_draft_does_not_light_the_publish_dot() {
    let (mut rt, _sent, site, _post) = publish_runtime("save-draft-dot", (1000.0, 700.0));
    rt.update(|s, tx| {
        assert!(s.post.front_matter_mut().unwrap().set_draft(true));
        rubric_app::state::details_changed(s, tx);
    });
    tell(&mut rt, Incoming::Notification {
        method: "rubric/publishStatus".into(),
        params: json!({ "at": null, "changed": false, "vercel": { "at": "2026-12-04T14:00:00Z", "changed": false } }),
    });
    rt.ime(Ime::Commit("More. ".into()));
    rt.frame(1.0 / 60.0);
    assert!(rt.find("toolbar-publish-changed").is_none(), "unsaved draft edits");
    rt.update(|s, _| assert!(rubric_app::state::save(s)));
    rt.frame(1.0 / 60.0);
    assert!(!rt.state.publish.saved_unanswered);
    assert!(rt.find("toolbar-publish-changed").is_none(), "saved draft edits");
    std::fs::remove_dir_all(&site).unwrap();
}

#[test]
fn another_site_starts_with_nothing_of_the_last_ones_publish() {
    let (mut rt, sent, site, _post) = publish_runtime("switch-a", (1000.0, 700.0));
    open_publish(&mut rt, &sent, json!({ "address": "https://a.example/", "at": "2026-12-01T10:00:00Z", "problems": [] }));
    ask(&mut rt, rubric_app::publish::Ask::Publish);
    assert!(rt.state.publish.running());
    let other = std::env::temp_dir().join(format!("rubric-app-publish-switch-b-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&other);
    std::fs::create_dir_all(other.join("pages/posts")).unwrap();
    std::fs::write(other.join("rubric.md"), "").unwrap();
    rt.update(|s, tx| {
        assert!(rubric_app::sites::switch_to_site(s, other.clone(), tx));
    });
    rt.frame(1.0 / 60.0);
    assert!(!rt.state.publish.running());
    assert!(!rubric_app::publish::open(&rt.state));
    assert_eq!(rt.state.publish.counts, None);
    assert_eq!(rt.state.publish.at, None);
    std::fs::remove_dir_all(&site).unwrap();
    std::fs::remove_dir_all(&other).unwrap();
}

// Roadmap step 7, sitting 2: Parts, every part the site can use, in the writing's place.

/// `rubric/library`'s answer: one part of the site's own asked for with words, a catalog part
/// for the writing, one that takes nothing, and a frame part.
fn parts_library() -> Value {
    json!({ "parts": [
        { "name": "tide-table", "label": "Tide table", "description": "A table.", "kind": "own", "place": "writing", "writing": true,
          "changeable": true, "date": "2026-11-20T10:00:05.000Z", "words": "when the water comes in", "uses": { "blocks": 0, "pages": 0 } },
        { "name": "quote", "label": "Quote", "description": "Words as said.", "kind": "catalog", "place": "writing", "group": "Writing",
          "writing": true, "changeable": true, "uses": { "blocks": 2, "pages": 1 } },
        { "name": "divider", "label": "Divider", "description": "A line across.", "kind": "catalog", "place": "writing", "group": "Layout",
          "writing": false, "empty": true, "changeable": true, "uses": { "blocks": 0, "pages": 0 } },
        { "name": "breadcrumbs", "label": "Breadcrumbs", "description": "Where the page is.", "kind": "catalog", "place": "site",
          "writing": false, "changeable": true, "uses": { "blocks": 0, "pages": 0 } },
    ] })
}

/// A site's post open in writing only, with Parts opened from the drawer's foot on its answered
/// list.
fn parts_open(name: &str, body: &str) -> (Runtime<State>, std::sync::mpsc::Receiver<Value>, PathBuf, PathBuf) {
    let (mut rt, sent, dir, _home, first, _second) = site_runtime(name);
    rt.update(move |s, tx| {
        s.page_url = Some("http://127.0.0.1:1415".into());
        rubric_app::toolbar::set_panes(s, rubric_app::toolbar::Panes::Write, tx);
    });
    settle(&mut rt);
    let body = body.to_string();
    rt.update(move |s, _| {
        s.edit = rune::TextEdit::new(&body);
        s.edit.set_caret(0);
    });
    settle(&mut rt);
    cmd_key(&mut rt, 'o', false);
    settle(&mut rt);
    press_named(&mut rt, "Parts");
    settle(&mut rt);
    assert!(rt.state.parts.open, "Parts at the drawer's foot opens it");
    let req = sent_method(&sent, "rubric/library");
    answer(&mut rt, &req, parts_library());
    settle(&mut rt);
    (rt, sent, dir, first)
}

#[test]
fn parts_opens_from_the_drawers_foot_and_its_close_puts_back_the_view_and_the_page() {
    let (mut rt, sent, dir, _) = parts_open("s30-open", "Low water.\n");
    assert!(rt.find("parts").is_some());
    assert_eq!(rt.state.split, 0.5, "the page comes back beside it");
    assert!(rt.elements().into_iter().any(|e| e.key.as_deref() == Some(rubric_app::parts::FIELD) && e.focused), "the field has the keys");
    // The groups: the site's own first; no frame part, and Rubric's row last.
    let lines = rubric_app::parts::lines(&rt.state.parts);
    let heads: Vec<String> = lines.iter().filter_map(|l| match l {
        rubric_app::parts::Line::Head(h) => Some(h.clone()),
        _ => None,
    }).collect();
    assert_eq!(heads.first().map(String::as_str), Some(rubric_app::parts::ON_SITE));
    assert!(lines.iter().all(|l| l.id() != Some("breadcrumbs")), "frame parts are Rubric's");
    assert_eq!(lines.last(), Some(&rubric_app::parts::Line::Rubric));
    // Down selects the first part, and the page is asked for its preview and shows it.
    press(&mut rt, Key::Down);
    assert_eq!(rt.state.parts.selected.as_deref(), Some("tide-table"));
    let req = sent_method(&sent, "rubric/libraryPreview");
    assert_eq!(req["params"]["name"], "tide-table");
    answer(&mut rt, &req, json!({ "url": "/posts/rubric-part/" }));
    assert_eq!(rt.state.parts.shown.as_deref(), Some("http://127.0.0.1:1415/posts/rubric-part/"));
    click(&mut rt, "parts-close");
    settle(&mut rt);
    assert!(!rt.state.parts.open);
    assert!(rt.find("parts").is_none());
    assert_eq!(rt.state.split, 1.0, "writing only again");
    assert_eq!(rt.state.parts.shown, None, "the page shows what it showed");
    assert!(std::iter::from_fn(|| sent.try_recv().ok()).any(|m| m["method"] == "rubric/libraryPreview" && m["params"].get("name").is_none()), "the preview goes");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_filter_finds_a_part_by_a_word_only_in_what_was_asked_for() {
    let (mut rt, sent, dir, _) = parts_open("s30-filter", "");
    type_text(&mut rt, "water");
    let found: Vec<String> = rubric_app::parts::lines(&rt.state.parts).iter().filter_map(|l| l.id().map(str::to_string)).collect();
    assert_eq!(found, ["tide-table"]);
    assert_eq!(rt.state.parts.selected.as_deref(), Some("tide-table"), "the first match is selected");
    for _ in 0..30 {
        rt.frame(1.0 / 60.0);
    }
    assert!(sent.try_iter().all(|m| !(m["method"] == "rubric/library" && m["params"].get("words").is_some())), "a match here asks nothing");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn words_nothing_matches_are_asked_after_the_pause_and_with_none_near_the_row_is_new_part() {
    let (mut rt, sent, dir, _) = parts_open("s30-new", "");
    type_text(&mut rt, "zq");
    assert!(rubric_app::parts::lines(&rt.state.parts).is_empty());
    for _ in 0..30 {
        rt.frame(1.0 / 60.0);
    }
    let req = sent_method(&sent, "rubric/library");
    assert_eq!(req["params"]["words"], "zq");
    answer(&mut rt, &req, json!({ "parts": [] }));
    let ids: Vec<String> = rubric_app::parts::lines(&rt.state.parts).iter().filter_map(|l| l.id().map(str::to_string)).collect();
    assert_eq!(ids, [rubric_app::parts::NEW_ROW]);
    // Enter on it: a `new:` block where the caret was, Parts closed, the draft's view asked.
    press(&mut rt, Key::Enter);
    settle(&mut rt);
    assert!(!rt.state.parts.open);
    assert_eq!(rt.state.edit.text, "::: new: zq\n:::");
    assert!(std::iter::from_fn(|| sent.try_recv().ok()).any(|m| m["method"] == "rubric/draft"), "the draft menu is asked for");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn enter_on_an_empty_caret_line_leaves_the_part_and_its_closer_with_the_writing_focused() {
    let (mut rt, _sent, dir, _) = parts_open("s30-enter", "Low water.\n\nAfter.\n");
    rt.update(|s, _| s.edit.set_caret("Low water.\n".len()));
    type_text(&mut rt, "quote");
    press(&mut rt, Key::Enter);
    settle(&mut rt);
    assert!(!rt.state.parts.open);
    assert_eq!(rt.state.edit.text, "Low water.\n::: quote\n:::\nAfter.\n");
    assert!(editor_focused(&rt));
    rt.update(|s, _| s.edit.undo());
    assert_eq!(rt.state.edit.text, "Low water.\n\nAfter.\n", "one undo");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn enter_on_a_written_line_adds_the_part_below_it_and_one_that_takes_nothing_has_no_closer() {
    let (mut rt, _sent, dir, _) = parts_open("s30-below", "Low water.\nAfter.");
    type_text(&mut rt, "divider");
    press(&mut rt, Key::Enter);
    settle(&mut rt);
    assert_eq!(rt.state.edit.text, "Low water.\n::: divider\nAfter.");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn only_the_last_row_leaves_parts_for_rubric_and_a_writing_part_in_rubric_md_does_nothing() {
    let (mut rt, sent, dir, _) = parts_open("s30-frame", "Low water.");
    rt.update(|s, tx| rubric_app::parts::select(s, Some(rubric_app::parts::RUBRIC_ROW.into()), tx));
    press(&mut rt, Key::Enter);
    settle(&mut rt);
    assert!(!rt.state.parts.open);
    assert!(rubric_app::rubric::is_doc(&rt.state), "Rubric opens");
    assert!(sent.try_iter().any(|m| m["method"] == "rubric/frame"));
    // rubric.md is no page: a writing part there does nothing.
    let (mut rt, _sent, dir2, _) = parts_open("s30-rubric", "Low water.");
    let rubric = dir2.join("rubric.md");
    rt.update(move |s, _| s.path = rubric);
    type_text(&mut rt, "quote");
    press(&mut rt, Key::Enter);
    settle(&mut rt);
    assert!(rt.state.parts.open, "the row does nothing");
    assert_eq!(rt.state.edit.text, "Low water.");
    std::fs::remove_dir_all(&dir).unwrap();
    std::fs::remove_dir_all(&dir2).unwrap();
}

#[test]
fn remove_on_the_sites_own_asks_and_keep_removes_nothing() {
    let (mut rt, sent, dir, _) = parts_open("s30-remove", "");
    click(&mut rt, "parts-more-tide-table");
    assert_eq!(top(&rt).as_deref(), Some(rubric_app::parts::MENU));
    assert!(rows(&rt).contains(&"remove".to_string()));
    rt.update(|s, tx| rubric_app::look::act(s, rubric_app::parts::MENU, rubric_app::panel::Taken::Chose("remove".into()), tx));
    rt.frame(1.0 / 60.0);
    assert_eq!(top(&rt).as_deref(), Some(rubric_app::parts::CONFIRM));
    // Unused: no count above the choice.
    assert!(rt.state.panels[0].rows.iter().all(|r| !matches!(r, Row::Title(_))));
    rt.update(|s, tx| rubric_app::look::act(s, rubric_app::parts::CONFIRM, rubric_app::panel::Taken::Chose("keep".into()), tx));
    settle(&mut rt);
    assert!(rt.state.panels.is_empty());
    assert!(rt.state.parts.open);
    assert!(sent.try_iter().all(|m| m["method"] != "rubric/libraryRemove"), "Keep removes nothing");
    // Remove asks the server by name.
    click(&mut rt, "parts-more-tide-table");
    rt.update(|s, tx| rubric_app::look::act(s, rubric_app::parts::MENU, rubric_app::panel::Taken::Chose("remove".into()), tx));
    rt.update(|s, tx| rubric_app::look::act(s, rubric_app::parts::CONFIRM, rubric_app::panel::Taken::Chose("remove".into()), tx));
    let req = sent_method(&sent, "rubric/libraryRemove");
    assert_eq!(req["params"]["name"], "tide-table");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Parts with the first part selected and its preview on the page.
fn parts_previewing(name: &str, body: &str) -> (Runtime<State>, std::sync::mpsc::Receiver<Value>, PathBuf) {
    let (mut rt, sent, dir, _) = parts_open(name, body);
    press(&mut rt, Key::Down);
    let req = sent_method(&sent, "rubric/libraryPreview");
    answer(&mut rt, &req, json!({ "url": "/posts/rubric-part/" }));
    assert!(rt.state.parts.shown.is_some());
    (rt, sent, dir)
}

#[test]
fn removing_the_part_on_the_page_puts_the_writers_page_back() {
    let (mut rt, _sent, dir) = parts_previewing("s30-remove-shown", "");
    rt.update(|s, tx| {
        rubric_app::parts::open_menu(s, "tide-table", tx);
        rubric_app::look::act(s, rubric_app::parts::MENU, rubric_app::panel::Taken::Chose("remove".into()), tx);
        rubric_app::look::act(s, rubric_app::parts::CONFIRM, rubric_app::panel::Taken::Chose("remove".into()), tx);
    });
    assert_eq!(rt.state.parts.shown, None);
    assert_eq!(rt.state.parts.selected, None);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_part_shown_on_the_page_reads_sample_not_draft() {
    let (rt, _sent, dir) = parts_previewing("s30-band", "");
    assert_eq!(rubric_app::band::label(&rt.state).map(|(l, _)| l), Some("Sample"));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_drawer_opened_over_parts_closes_it_and_its_preview() {
    let (mut rt, sent, dir) = parts_previewing("s30-drawer", "");
    rt.update(|s, tx| rubric_app::drawer::open(s, tx));
    settle(&mut rt);
    assert!(!rt.state.parts.open);
    assert_eq!(rt.state.parts.shown, None);
    assert!(std::iter::from_fn(|| sent.try_recv().ok()).any(|m| m["method"] == "rubric/libraryPreview" && m["params"].get("name").is_none()));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_part_inserted_from_page_only_brings_the_writing_back_beside_the_page() {
    let (mut rt, _sent, dir, _) = parts_open("s30-page-only", "Low water.");
    rt.update(|s, tx| rubric_app::toolbar::set_panes(s, rubric_app::toolbar::Panes::Page, tx));
    settle(&mut rt);
    assert!(rt.state.parts.open && rubric_app::parts::in_column(&rt.state), "Parts stays, as the page's column");
    type_text(&mut rt, "quote");
    press(&mut rt, Key::Enter);
    settle(&mut rt);
    assert!(!rt.state.parts.open);
    assert_eq!(rt.state.split, 0.5);
    assert_eq!(rt.state.edit.text, "Low water.\n::: quote\n:::");
    assert!(editor_focused(&rt));
    std::fs::remove_dir_all(&dir).unwrap();
}

// ===========================================================================
// Interface pass, sitting 4: Vim keys
// ===========================================================================

/// `runtime` with Vim keys on: the writing in Normal.
fn vim_runtime(text: &str, caret: usize) -> Runtime<State> {
    let mut rt = runtime(text, caret);
    rt.update(|s, _| rubric_app::state::set_vim(s, true));
    rt.frame(1.0 / 60.0);
    rt
}

fn typed_keys(rt: &mut Runtime<State>, keys: &str) {
    for c in keys.chars() {
        press(rt, Key::Text(c.to_string()));
    }
}

#[test]
fn vim_keys_are_off_by_default_and_letters_type() {
    let mut rt = runtime("ab", 1);
    assert!(!rt.state.vim_on);
    typed_keys(&mut rt, "j");
    assert_eq!(rt.state.edit.text, "ajb");
}

#[test]
fn in_normal_j_moves_the_caret_and_changes_no_text() {
    let mut rt = vim_runtime("one\ntwo", 1);
    assert_eq!(rt.state.vim.mode, rubric_app::vim::Mode::Normal);
    typed_keys(&mut rt, "j");
    assert_eq!(rt.state.edit.text, "one\ntwo");
    assert_eq!(rt.state.edit.range(), (5, 5));
    assert_eq!(rt.state.version, 1, "nothing was sent as a change");
    // A letter from the input method reaches no text either.
    rt.ime(Ime::Commit("q".into()));
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.edit.text, "one\ntwo");
    assert!(rt.find("vim-mode").is_some(), "Normal is shown");
}

#[test]
fn i_a_letter_and_esc_leave_the_letter_and_normal() {
    let mut rt = vim_runtime("ab", 1);
    typed_keys(&mut rt, "ix");
    assert_eq!(rt.state.vim.mode, rubric_app::vim::Mode::Insert);
    assert_eq!(text_of(&rt, "vim-mode").as_deref(), Some(rubric_app::vim::Mode::Insert.word()), "the shelf says Insert");
    press(&mut rt, Key::Escape);
    assert_eq!(rt.state.edit.text, "axb");
    assert_eq!(rt.state.vim.mode, rubric_app::vim::Mode::Normal);
    assert!(editor_focused(&rt));
    typed_keys(&mut rt, "z");
    assert_eq!(rt.state.edit.text, "axb", "Normal again: z types nothing");
}

#[test]
fn ctrl_r_redoes_in_normal() {
    let mut rt = vim_runtime("abc", 0);
    typed_keys(&mut rt, "xu");
    assert_eq!(rt.state.edit.text, "abc");
    rt.key(KeyEvent { key: Key::Command('r'), mods: Mods { cmd: true, ..Mods::default() } });
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.edit.text, "bc");
}

#[test]
fn esc_with_a_panel_open_closes_the_panel_and_keeps_the_mode() {
    let mut rt = vim_runtime("ab", 1);
    typed_keys(&mut rt, "i");
    rt.update(|s, _| s.panels = vec![rubric_app::toolbar::view_panel(s)]);
    rt.frame(1.0 / 60.0);
    press(&mut rt, Key::Escape);
    assert!(rt.state.panels.is_empty(), "the panel closed");
    assert_eq!(rt.state.vim.mode, rubric_app::vim::Mode::Insert, "and Insert stays");
    press(&mut rt, Key::Escape);
    assert_eq!(rt.state.vim.mode, rubric_app::vim::Mode::Normal);
}

#[test]
fn tab_in_normal_opens_the_line_menu_and_no_pick_is_offered() {
    let text = "a\n::: a quote\n:::";
    let end = rubric_app::position::line_range(text, 1).end;
    let mut rt = vim_runtime(text, end);
    let (client, sent) = rubric_app::lsp::Client::recording();
    rubric_app::state::connected(&mut rt.state, client);
    rt.frame(1.0 / 60.0);
    // At the `:::` line's end in Normal: never asked for a pick.
    typed_keys(&mut rt, "$");
    assert!(std::iter::from_fn(|| sent.try_recv().ok()).all(|m| m["method"] != "textDocument/inlineCompletion"));
    assert!(rt.find("ghost").is_none());
    press(&mut rt, Key::Tab);
    assert_eq!(rt.state.edit.text, text, "Tab types nothing");
    assert!(editor_focused(&rt));
    let asked: Vec<String> = std::iter::from_fn(|| sent.try_recv().ok()).filter_map(|m| m["method"].as_str().map(str::to_string)).collect();
    assert!(asked.iter().any(|m| m.starts_with("rubric/")), "Tab asks for the line's menu: {asked:?}");
}

#[test]
fn o_then_an_opener_and_a_space_still_closes_the_part() {
    let mut rt = vim_runtime("a", 0);
    typed_keys(&mut rt, "o:::");
    press(&mut rt, Key::Text(" ".into()));
    assert_eq!(rt.state.edit.text, "a\n::: \n:::");
    press(&mut rt, Key::Escape);
    typed_keys(&mut rt, "u");
    assert_eq!(rt.state.edit.text, "a", "o, the opener and its closer undo as one step");
}

#[test]
fn esc_in_rubric_stays_in_rubric() {
    let (mut rt, _sent, dir, _first) = s28_rubric("vim-esc");
    rt.update(|s, _| rubric_app::state::set_vim(s, true));
    rt.frame(1.0 / 60.0);
    typed_keys(&mut rt, "i");
    press(&mut rt, Key::Escape);
    press(&mut rt, Key::Escape);
    settle(&mut rt);
    assert!(rubric_app::rubric::is_doc(&rt.state));
    assert!(editor_focused(&rt));
    assert_eq!(rt.state.vim.mode, rubric_app::vim::Mode::Normal);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_title_field_is_not_modal() {
    let mut rt = vim_runtime("---\ntitle: Hi\n---\n\nbody", 0);
    rt.update(|s, tx| {
        let end = s.title_edit.text.len();
        s.title_edit.set_caret(end);
        tx.focus("post-title", false);
    });
    rt.frame(1.0 / 60.0);
    typed_keys(&mut rt, "j");
    assert_eq!(rt.state.title_edit.text, "Hij");
}

#[test]
fn vim_keys_on_in_settings_saves_and_the_next_start_is_in_normal() {
    let dir = config("vim-persist");
    let mut rt = settings_runtime(&dir, false);
    let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let s2 = seen.clone();
    rt.update(move |s, _| s.on_vim = Some(Box::new(move |on| s2.lock().unwrap().push(on))));
    click_settings(&mut rt, "settings-vim-on");
    assert!(rt.state.vim);
    assert_eq!(*seen.lock().unwrap(), vec![true], "the main window is told");
    assert!(rubric_app::settings::load_app_settings(&dir).vim);
    let mut main = runtime("ab", 1);
    rt_load(&mut main, &dir);
    assert!(main.state.vim_on);
    assert_eq!(main.state.vim.mode, rubric_app::vim::Mode::Normal);
    click_settings(&mut rt, "settings-vim-off");
    assert!(!rubric_app::settings::load_app_settings(&dir).vim);
    let _ = std::fs::remove_dir_all(dir);
}

fn rt_load(rt: &mut Runtime<State>, dir: &std::path::Path) {
    let dir = dir.to_path_buf();
    rt.update(move |s, _| rubric_app::state::load_saved_settings(s, Some(&dir)));
    rt.frame(1.0 / 60.0);
}

#[test]
fn the_line_end_block_shows_only_inside_the_writings_view() {
    let text = format!("one\n\n{}\nlast", "words\n".repeat(200));
    let mut rt = vim_runtime(&text, 4);
    for _ in 0..5 {
        rt.frame(1.0 / 60.0);
    }
    assert!(rt.find("vim-block").is_some(), "on the empty line in view");
    // The empty line under the last: far below the view, not scrolled to.
    let end = text.len();
    rt.update(move |s, _| {
        s.edit.set_caret(end);
        s.edit.insert("\n");
    });
    rt.update(move |s, _| s.edit.set_caret(end + 1));
    rt.frame(1.0 / 60.0);
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.edit.range(), (end + 1, end + 1));
    assert!(rt.find("vim-block").is_none(), "nothing drawn below the writing's view");
}

#[test]
fn switching_posts_starts_the_next_in_clean_normal_and_a_yanked_line_pastes() {
    let (mut rt, _sent, dir, _home, first, second) = site_runtime("vim-switch");
    let clip = rune::clipboard::memory();
    rt.use_clipboard(&clip);
    std::fs::write(&first, "---\ntitle: First\n---\n\nalpha\nbeta\n").unwrap();
    std::fs::write(&second, "---\ntitle: Second\n---\n\ngamma\n").unwrap();
    let (f, t) = (first.clone(), std::fs::read_to_string(&first).unwrap());
    rt.update(move |s, _| rubric_app::state::open_document(s, f, t));
    rt.update(|s, _| rubric_app::state::set_vim(s, true));
    rt.update(|_, tx| tx.focus("editor", false));
    rt.frame(1.0 / 60.0);
    typed_keys(&mut rt, "yyjv");
    assert_eq!(rt.state.vim.mode, rubric_app::vim::Mode::Visual);
    let (p, t) = (second.clone(), std::fs::read_to_string(&second).unwrap());
    rt.update(move |s, _| rubric_app::state::open_document(s, p, t));
    rt.update(|_, tx| tx.focus("editor", false));
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.vim.mode, rubric_app::vim::Mode::Normal);
    assert_eq!(rt.state.edit.range(), (0, 0), "nothing selected from the last post");
    typed_keys(&mut rt, "p");
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.edit.text, "gamma\nalpha\n");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_press_in_the_writing_ends_visual_at_the_caret() {
    let mut rt = vim_runtime("abcdef", 1);
    typed_keys(&mut rt, "vl");
    // A press puts the caret elsewhere; the window's frame hook then calls `moved`.
    rt.update(|s, _| {
        s.edit.set_caret(5);
        rubric_app::state::moved(s);
    });
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.vim.mode, rubric_app::vim::Mode::Normal);
    assert_eq!(rt.state.edit.range(), (5, 5));
    assert!(rt.find("vim-mode").is_some());
    typed_keys(&mut rt, "x");
    assert_eq!(rt.state.edit.text, "abcde");
}

/// Vim keys on from a config folder holding `app.json` and this `vimrc`.
fn vimrc_runtime(name: &str, text: &str, caret: usize, vimrc: &str) -> (Runtime<State>, std::path::PathBuf) {
    let dir = config(name);
    std::fs::write(dir.join("app.json"), r#"{"vim":true}"#).unwrap();
    std::fs::write(dir.join("vimrc"), vimrc).unwrap();
    let mut rt = runtime(text, caret);
    // As the window runs it: held keys are played from the poll.
    rt.poll = Some(rubric_app::state::poll);
    rt_load(&mut rt, &dir);
    (rt, dir)
}

#[test]
fn a_vimrc_jk_leaves_insert_and_the_change_is_sent() {
    let (mut rt, dir) = vimrc_runtime("vimrc-jk", "", 0, "\" mine\ninoremap jk <Esc>\nset number\n");
    typed_keys(&mut rt, "ihij");
    assert_eq!(rt.state.edit.text, "hij");
    let version = rt.state.version;
    typed_keys(&mut rt, "k");
    assert_eq!(rt.state.vim.mode, rubric_app::vim::Mode::Normal);
    assert_eq!(rt.state.edit.text, "hi");
    assert!(rt.state.version > version, "the taken-back j is a change");
    assert!(rt.find("vim-mode").is_some());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_held_map_key_plays_alone_once_its_time_is_up() {
    let (mut rt, dir) = vimrc_runtime("vimrc-held", "abc", 0, "nnoremap xx dd\nset timeoutlen=100");
    typed_keys(&mut rt, "x");
    assert_eq!(rt.state.edit.text, "abc", "held for the map");
    // No other key: once the time is up the `x` goes alone.
    for _ in 0..12 {
        rt.frame(1.0 / 60.0);
    }
    assert_eq!(rt.state.edit.text, "bc");
    typed_keys(&mut rt, "xx");
    assert_eq!(rt.state.edit.text, "", "xx is dd");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_vimrc_is_read_again_when_vim_keys_come_on() {
    let (mut rt, dir) = vimrc_runtime("vimrc-again", "ab", 0, "nnoremap L $");
    let d = dir.clone();
    rt.update(move |s, _| {
        s.look.config = Some(d);
        rubric_app::state::set_vim(s, false);
    });
    std::fs::write(dir.join("vimrc"), "nnoremap H $").unwrap();
    rt.update(|s, _| rubric_app::state::set_vim(s, true));
    typed_keys(&mut rt, "H");
    assert_eq!(rt.state.edit.range(), (1, 1), "H is the new file's $");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn edit_shows_in_settings_with_vim_keys_on_and_closes_settings() {
    let dir = config("vimrc-edit-button");
    let mut rt = settings_runtime(&dir, false);
    assert!(rt.find("settings-vimrc").is_none());
    click_settings(&mut rt, "settings-vim-on");
    let (asked, hidden) = (std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)), std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)));
    let (a, h) = (asked.clone(), hidden.clone());
    rt.update(move |s, _| {
        s.on_edit_vimrc = Some(Box::new(move || a.store(true, std::sync::atomic::Ordering::SeqCst)));
        s.on_hidden = Some(Box::new(move || h.store(true, std::sync::atomic::Ordering::SeqCst)));
    });
    click_settings(&mut rt, "settings-vimrc");
    assert!(asked.load(std::sync::atomic::Ordering::SeqCst), "the main window opens the vimrc");
    assert!(hidden.load(std::sync::atomic::Ordering::SeqCst), "Settings closes");
    let _ = std::fs::remove_dir_all(dir);
}

fn methods(sent: &std::sync::mpsc::Receiver<Value>) -> Vec<(String, String)> {
    std::iter::from_fn(|| sent.try_recv().ok())
        .filter_map(|m| {
            let uri = m["params"]["textDocument"]["uri"].as_str().or(m["params"]["uri"].as_str()).unwrap_or("").to_string();
            m["method"].as_str().map(|x| (x.to_string(), uri))
        })
        .collect()
}

#[test]
fn the_vimrc_opens_in_the_writing_and_the_site_server_never_hears_of_it() {
    let (mut rt, sent, dir, _home, first, _second) = site_runtime("vimrc-open");
    let cfg = dir.join("config");
    let c = cfg.clone();
    rt.update(move |s, _| s.look.config = Some(c));
    let site = rt.state.current_site.clone();
    rt.update(|s, tx| assert!(rubric_app::state::open_vimrc(s, tx)));
    rt.frame(1.0 / 60.0);
    assert!(rt.state.post.is_vimrc());
    assert_eq!(rt.state.title, "vimrc");
    assert_eq!(rt.state.edit.text, rubric_app::state::VIMRC_EXAMPLE, "a new vimrc opens with the example");
    assert!(rt.state.spans.is_empty(), "plain text");
    assert_eq!(rt.state.current_site, site);
    let first_uri = rubric_app::state::file_uri(&first);
    let vimrc_uri = rubric_app::state::file_uri(&cfg.join("vimrc"));
    let seen = methods(&sent);
    assert!(seen.contains(&("textDocument/didClose".into(), first_uri)), "the post is closed: {seen:?}");
    // Typing, a part's opener and a space, and Tab: nothing about the vimrc reaches the server.
    typed_keys(&mut rt, "x::: a quote ");
    press(&mut rt, Key::Tab);
    rt.update(|s, _| assert!(rubric_app::state::save(s)));
    assert!(rt.state.edit.text.starts_with("x::: a quote \""), "no closer: {:?}", rt.state.edit.text);
    let seen = methods(&sent);
    assert!(seen.iter().all(|(m, u)| *u != vimrc_uri && !m.starts_with("textDocument/") && m != "rubric/cursor"), "{seen:?}");
    assert!(cfg.join("vimrc").is_file(), "saving makes the config folder");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_saved_vimrc_maps_keys_at_once_and_posts_keep_its_maps() {
    let (mut rt, sent, dir, _home, first, _second) = site_runtime("vimrc-save");
    let cfg = dir.join("config");
    let c = cfg.clone();
    rt.update(move |s, _| {
        s.look.config = Some(c);
        rubric_app::state::set_vim(s, true);
    });
    rt.update(|s, tx| assert!(rubric_app::state::open_vimrc(s, tx)));
    rt.frame(1.0 / 60.0);
    // At the example's end in Insert: `inoremap jk <Esc>` typed, then saved.
    typed_keys(&mut rt, "GA");
    press(&mut rt, Key::Enter);
    typed_keys(&mut rt, "inoremap jk <Esc>");
    press(&mut rt, Key::Escape);
    assert!(rt.state.vim.keymap.is_empty(), "not before it is saved");
    rt.update(|s, _| assert!(rubric_app::state::save(s)));
    assert!(std::fs::read_to_string(cfg.join("vimrc")).unwrap().ends_with("inoremap jk <Esc>"));
    assert_eq!(rt.state.vim.keymap.insert.len(), 1);
    // In the vimrc itself, at once.
    typed_keys(&mut rt, "ojk");
    assert_eq!(rt.state.vim.mode, rubric_app::vim::Mode::Normal);
    // Back to Rubric (Ctrl+Shift+L), then a post (as the drawer opens one): the maps hold.
    rt.update(|s, tx| rubric_app::rubric::open(s, tx));
    rt.frame(1.0 / 60.0);
    assert!(rubric_app::rubric::is_doc(&rt.state));
    rt.update(move |s, tx| assert!(rubric_app::state::switch_document(s, first, tx)));
    rt.frame(1.0 / 60.0);
    assert!(rt.state.post.is_managed());
    let _ = methods(&sent);
    typed_keys(&mut rt, "ihij");
    let version = rt.state.version;
    typed_keys(&mut rt, "k");
    assert_eq!(rt.state.vim.mode, rubric_app::vim::Mode::Normal);
    assert!(rt.state.edit.text.starts_with("hiFirst body."), "{:?}", rt.state.edit.text);
    assert!(rt.state.version > version);
    assert!(methods(&sent).iter().any(|(m, _)| m == "textDocument/didChange"), "the post is the server's again");
    let _ = std::fs::remove_dir_all(dir);
}


// ===========================================================================
// Vim: the shelf
// ===========================================================================

#[test]
fn the_vim_shelf_names_each_mode_at_the_bands_height() {
    use rubric_app::vim::Mode;
    let mut rt = vim_runtime("one\ntwo", 1);
    let check = |rt: &Runtime<State>, mode: Mode| {
        assert_eq!(rt.state.vim.mode, mode);
        assert_eq!(text_of(rt, "vim-mode").as_deref(), Some(mode.word()), "{mode:?}");
        assert_eq!(rect_of(rt, "vim-shelf")[3], rubric_app::band::HEIGHT);
    };
    check(&rt, Mode::Normal);
    typed_keys(&mut rt, "i");
    check(&rt, Mode::Insert);
    press(&mut rt, Key::Escape);
    typed_keys(&mut rt, "v");
    check(&rt, Mode::Visual);
    press(&mut rt, Key::Escape);
    typed_keys(&mut rt, "V");
    check(&rt, Mode::VisualLine);
    rt.update(|s, _| rubric_app::state::set_vim(s, false));
    rt.frame(1.0 / 60.0);
    assert!(rt.find("vim-shelf").is_none(), "Vim off");
}

#[test]
fn the_vim_shelf_shows_the_pending_command_until_it_ends() {
    let mut rt = vim_runtime("one two", 0);
    assert!(rt.find("vim-pending").is_none());
    typed_keys(&mut rt, "2d");
    assert_eq!(text_of(&rt, "vim-pending"), Some(rt.state.vim.pending()));
    assert!(!rt.state.vim.pending().is_empty());
    press(&mut rt, Key::Escape);
    assert!(rt.find("vim-pending").is_none(), "Esc ends it");
    typed_keys(&mut rt, "ysiw\"");
    assert_eq!(rt.state.edit.text, "\"one\" two");
    assert!(rt.find("vim-pending").is_none(), "the command ended");
}

#[test]
fn the_vim_shelf_hides_in_rubric_list_and_links_but_not_text() {
    let (mut rt, _sent, dir, _first) = s28_rubric("vim-shelf-rubric");
    rt.update(|s, _| rubric_app::state::set_vim(s, true));
    settle(&mut rt);
    assert!(rt.find("vim-shelf").is_some(), "Rubric's Text is writing");
    click(&mut rt, "rubric-view-list");
    settle(&mut rt);
    assert!(rt.state.rubric.open);
    assert!(rt.find("vim-shelf").is_none(), "List");
    click(&mut rt, "rubric-view-text");
    settle(&mut rt);
    assert!(rt.find("vim-shelf").is_some());
    rt.update(|s, tx| rubric_app::rubric::open_links(s, tx));
    settle(&mut rt);
    assert!(rt.state.rubric.links_from.is_some());
    assert!(rt.find("vim-shelf").is_none(), "the header's links");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_writing_then_the_shelf_then_the_status_line_stack_without_gaps() {
    let text = "The path climbs behind the church.\n\n::: new: a tide clock\n:::\n";
    let mut rt = vim_runtime(text, "The path climbs behind the church.\n\n::: n".len());
    settle(&mut rt);
    let (w, shelf, status, pane) = (rect_of(&rt, "writing"), rect_of(&rt, "vim-shelf"), rect_of(&rt, "status"), rect_of(&rt, "writing-pane"));
    assert_eq!(w[1] + w[3], shelf[1], "the writing ends where the shelf starts");
    assert_eq!(shelf[1] + shelf[3], status[1], "the shelf ends where the status line starts");
    assert_eq!(status[1] + status[3], pane[1] + pane[3], "the status line is the pane's last");
    // A short post does not scroll under them.
    let body = rect_of(&rt, "writing-body");
    assert!(body[3] <= w[3], "{body:?} fits {w:?}");
    rt.wheel(w[0] + 50.0, w[1] + 50.0, -500.0);
    settle(&mut rt);
    assert_eq!(rect_of(&rt, "writing-body")[1], body[1], "nothing scrolled");
}

#[test]
fn a_draft_edge_behind_the_shelf_is_not_drawn() {
    // Line 16's bottom falls between the shelf's top and the pane's bottom.
    let line = 16;
    let mut lines: Vec<String> = (0..60).map(|i| format!("line {i}")).collect();
    lines[line] = "::: new: a tide clock".into();
    lines[line + 1] = ":::".into();
    let text = lines.join("\n");
    let mut rt = vim_runtime(&text, 0);
    settle(&mut rt);
    let key = format!("draft-edge-{line}");
    let shelf = rect_of(&rt, "vim-shelf");
    let r = rt.text_line("editor", rubric_app::position::line_range(&text, line as u32).start).unwrap().rect;
    assert!(r[1] + r[3] > shelf[1] && r[1] + r[3] <= shelf[1] + shelf[3], "the line ends behind the shelf: {r:?} {shelf:?}");
    assert!(rt.find(&key).is_none(), "behind the shelf");
    rt.update(|s, _| rubric_app::state::set_vim(s, false));
    settle(&mut rt);
    assert!(rt.find(&key).is_some(), "drawn once the shelf is gone");
}

// --- Spellcheck ---

fn underlined(rt: &Runtime<State>) -> Vec<String> {
    let s = &rt.state;
    s.spans.iter().filter(|sp| sp.underline.is_some()).map(|sp| s.edit.text[sp.start as usize..sp.end as usize].to_string()).collect()
}

/// The writing checked as the worker would answer, the config in `dir`.
fn spell_runtime(dir: &std::path::Path, text: &str, caret: usize) -> Runtime<State> {
    let mut rt = runtime(text, caret);
    let d = dir.to_path_buf();
    rt.update(move |s, _| {
        s.look.config = Some(d);
        rubric_app::spell::check_now(s);
        rubric_app::spell::suggest_now(s);
    });
    rt.frame(1.0 / 60.0);
    rt
}

#[test]
fn add_word_takes_the_underline_off_at_once_and_keeps_the_word() {
    let dir = config("spell-add");
    let mut rt = spell_runtime(&dir, "Jevv reads. Jevv picks.", 1);
    assert_eq!(underlined(&rt), ["Jevv", "Jevv"]);
    for _ in 0..10 {
        rt.frame(1.0 / 60.0);
    }
    let (x, y) = rt.find("row-spell-add").expect("Add word is drawn");
    rt.pointer_down(x, y);
    rt.frame(1.0 / 60.0);
    rt.pointer_up(x, y);
    rt.frame(1.0 / 60.0);
    assert!(underlined(&rt).is_empty());
    assert!(rt.state.panels.is_empty());
    assert_eq!(rubric_app::spell::load_user(&dir), ["Jevv"]);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn spellcheck_off_in_settings_clears_the_marks_and_is_kept() {
    let dir = config("spell-off");
    let mut st = settings_runtime(&dir, false);
    let said = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let w = said.clone();
    st.update(move |s, _| s.on_spellcheck = Some(Box::new(move |on| w.lock().unwrap().push(on))));
    click_settings(&mut st, "settings-spellcheck-off");
    assert_eq!(*said.lock().unwrap(), [false]);
    let saved: Value = serde_json::from_str(&std::fs::read_to_string(dir.join("app.json")).unwrap()).unwrap();
    assert_eq!(saved["spellcheck"], Value::Bool(false));

    let mut rt = spell_runtime(&dir, "We recieve it.", 5);
    assert_eq!(rt.state.panels.last().map(|p| p.id.as_str()), Some("spell"));
    rt.update(|s, _| rubric_app::state::set_spellcheck(s, false));
    rt.frame(1.0 / 60.0);
    assert!(underlined(&rt).is_empty() && rt.state.panels.is_empty());
    rt.update(|s, _| rubric_app::spell::check_now(s));
    assert!(underlined(&rt).is_empty(), "off checks nothing");
    rt.update(|s, _| {
        rubric_app::state::set_spellcheck(s, true);
        rubric_app::spell::check_now(s);
    });
    assert_eq!(underlined(&rt), ["recieve"]);

    // Off from `app.json` at start.
    let mut rt = runtime("We recieve it.", 0);
    rt_load(&mut rt, &dir);
    rt.update(|s, _| rubric_app::spell::check_now(s));
    assert!(underlined(&rt).is_empty());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_vimrc_is_never_checked() {
    let dir = config("spell-vimrc");
    let mut rt = runtime("", 0);
    let d = dir.clone();
    rt.update(move |s, tx| {
        s.look.config = Some(d);
        assert!(rubric_app::state::open_vimrc(s, tx));
    });
    rt.frame(1.0 / 60.0);
    assert!(rt.state.post.is_vimrc());
    typed_keys(&mut rt, "nnoremap recieve teh ");
    rt.update(|s, _| rubric_app::spell::check_now(s));
    rt.frame(1.0 / 60.0);
    assert!(rt.state.spell.misses.is_empty() && underlined(&rt).is_empty());
    let _ = std::fs::remove_dir_all(dir);
}

/// `rubric/pages` with each page's address, and a tag with its own page.
fn pages_with_urls(home: &PathBuf, first: &PathBuf, second: &PathBuf, water: &PathBuf) -> Value {
    json!({
        "site": "Low Tide",
        "pages": [
            { "uri": rubric_app::state::file_uri(home), "url": "/", "kind": "home", "title": "Low Tide", "draft": false },
            { "uri": rubric_app::state::file_uri(first), "url": "/posts/first/", "kind": "post", "title": "First walk", "date": "2026-06-12", "draft": true },
            { "uri": rubric_app::state::file_uri(second), "url": "/posts/the-second/", "kind": "post", "title": "Second walk", "date": "2025-11-04", "draft": false, "tags": ["Water"] }
        ],
        "tags": [{ "name": "Water", "slug": "water", "count": 1, "page": { "uri": rubric_app::state::file_uri(water), "url": "/tags/water/", "kind": "tag", "title": "Water", "draft": false } }]
    })
}

fn link_site(name: &str) -> (Runtime<State>, std::sync::mpsc::Receiver<Value>, PathBuf, PathBuf, PathBuf, PathBuf) {
    let (mut rt, sent, dir, home, first, second) = site_runtime(name);
    let water = dir.join("pages/tags/water/_index.md");
    std::fs::create_dir_all(water.parent().unwrap()).unwrap();
    std::fs::write(&water, "---\ntitle: Water\n---\n\nBy the water.\n").unwrap();
    let reply = pages_with_urls(&home, &first, &second, &water);
    rt.update(move |s, _| {
        s.site_pages = rubric_app::state::SitePages::parse(&reply);
        s.page_url = Some("http://127.0.0.1:1415/".into());
        s.page_path = Some("/posts/first/".into());
    });
    (rt, sent, dir, first, second, water)
}

#[test]
fn a_link_clicked_in_the_page_opens_its_document_by_the_servers_address() {
    let (mut rt, sent, dir, first, second, water) = link_site("page-link");
    let tags = rt.state.site_pages.as_ref().unwrap().tag_pages.clone();
    assert_eq!(tags.len(), 1, "a tag's own page is kept for finding by address");
    assert!(rt.state.site_pages.as_ref().unwrap().pages.iter().all(|p| p.url.is_some()));

    // The slug's address, not the file's name, with a fragment.
    let mut sentcmds = vec![rubric_app::page::PageCmd::Reload];
    rt.update(|s, tx| sentcmds = rubric_app::state::page_link(s, "/posts/The-Second#tide", tx));
    assert!(sentcmds.is_empty());
    assert_eq!(rt.state.path, second);
    let msgs: Vec<Value> = std::iter::from_fn(|| sent.try_recv().ok()).collect();
    assert!(msgs.iter().any(|m| m["method"] == "textDocument/didClose"), "the old document closes");
    assert!(msgs.iter().any(|m| m["method"] == "textDocument/didOpen" && m["params"]["textDocument"]["uri"] == rubric_app::state::file_uri(&second)));

    // A tag's own page.
    rt.update(|s, tx| { rubric_app::state::page_link(s, "/tags/water/", tx); });
    assert_eq!(rt.state.path, water);

    // Back to the first; then a link to where it already is changes nothing.
    rt.update(|s, tx| { rubric_app::state::page_link(s, "/posts/first/", tx); });
    assert_eq!(rt.state.path, first);
    while sent.try_recv().is_ok() {}
    rt.update(|s, tx| { rubric_app::state::page_link(s, "/posts/first/?x=1#top", tx); });
    assert_eq!(rt.state.path, first);
    assert!(sent.try_recv().is_err(), "nothing sent for the open document");

    // A list page, a feed, the sample: the page browses, the writing stays.
    for path in ["/posts/", "/index.xml", "/posts/rubric-sample/", "/nowhere/"] {
        rt.update(|s, tx| { rubric_app::state::page_link(s, path, tx); });
        assert_eq!(rt.state.path, first, "{path}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_page_link_leaves_the_writing_alone_under_rubric_and_the_other_screens() {
    let (mut rt, _sent, dir, first, _second, _water) = link_site("page-link-screens");
    for screen in ["rubric", "theme", "parts", "sites", "waiting"] {
        rt.update(|s, _| { match screen {
            "rubric" => s.rubric.open = true,
            "theme" => s.site_theme.open = true,
            "parts" => s.parts.open = true,
            "sites" => s.sites.open = true,
            _ => s.waiting_for_page = true,
        } });
        rt.update(|s, tx| { rubric_app::state::page_link(s, "/posts/the-second/", tx); });
        assert_eq!(rt.state.path, first, "{screen}");
        rt.update(|s, _| {
            s.rubric.open = false;
            s.site_theme.open = false;
            s.parts.open = false;
            s.sites.open = false;
            s.waiting_for_page = false;
        });
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_page_link_the_writing_cannot_follow_puts_the_page_back() {
    let (mut rt, _sent, dir, first, _second, _water) = link_site("page-link-refused");
    // Unsaved writing, and the file changed on disk: a conflict, which refuses leaving.
    rt.ime(Ime::Commit("App version.\n".into()));
    rt.frame(1.0 / 60.0);
    std::fs::write(&first, "---\ntitle: Disk\n---\n\nElsewhere.\n").unwrap();
    rt.window_focus(false);
    rt.frame(1.0 / 60.0);
    rt.window_focus(true);
    rt.frame(1.0 / 60.0);
    assert!(rt.state.disk_conflict);
    let mut cmds = Vec::new();
    rt.update(|s, tx| cmds = rubric_app::state::page_link(s, "/posts/the-second/", tx));
    assert_eq!(rt.state.path, first, "the conflict keeps the document open");
    assert_eq!(cmds, vec![rubric_app::page::PageCmd::Load("http://127.0.0.1:1415/posts/first/".into())]);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_open_documents_page_comes_back_after_browsing_away() {
    let (mut rt, _sent, dir, _first, _second, _water) = link_site("page-back");
    rt.update(|s, _| {
        rubric_app::state::page_loaded(s, "http://127.0.0.1:1415/posts/first/");
    });
    assert!(rubric_app::state::page_to_open(&rt.state).is_empty(), "already on it");
    rt.update(|s, _| {
        rubric_app::state::page_loaded(s, "http://127.0.0.1:1415/tags/water/");
    });
    assert_eq!(rubric_app::state::page_to_open(&rt.state), vec![rubric_app::page::PageCmd::Load("http://127.0.0.1:1415/posts/first/".into())]);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_rubric_problem_in_publish_opens_rubric_whole() {
    let (mut rt, _sent, dir, _first, _second, _water) = link_site("publish-rubric");
    let uri = rubric_app::state::file_uri(&dir.join("rubric.md"));
    rt.update(move |s, tx| rubric_app::publish::asked(s, rubric_app::publish::Ask::Page(uri), tx));
    assert_eq!(rt.state.post, rubric_app::post::Post::Rubric);
    assert_eq!(rt.state.path, dir.join("rubric.md"));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_page_link_before_the_list_of_pages_asks_for_it_and_follows_when_it_comes() {
    let (mut rt, sent, dir, home, first, second) = site_runtime("page-link-wait");
    let water = dir.join("pages/tags/water/_index.md");
    rt.update(|s, tx| { rubric_app::state::page_link(s, "/posts/the-second/", tx); });
    assert_eq!(rt.state.path, first);
    let req = std::iter::from_fn(|| sent.try_recv().ok()).find(|m| m["method"] == "rubric/pages").expect("asks rubric/pages");
    tell(&mut rt, Incoming::Response { id: req["id"].as_i64().unwrap(), result: Ok(pages_with_urls(&home, &first, &second, &water)) });
    assert_eq!(rt.state.path, second, "followed once the list came");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_page_link_leaves_a_block_of_rubric_alone() {
    let (mut rt, _sent, dir, first, _second, _water) = link_site("page-link-block");
    let (block, _) = rubric_app::post::split_block("::: banner\nHi.\n:::\n", "banner", "Banner", 0, 2).unwrap();
    rt.update(|s, _| s.post = rubric_app::post::Post::Block(block));
    let mut cmds = vec![rubric_app::page::PageCmd::Load("unset".into())];
    rt.update(|s, tx| cmds = rubric_app::state::page_link(s, "/posts/the-second/", tx));
    assert_eq!(rt.state.path, first);
    assert!(cmds.is_empty(), "the page browses");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_document_opened_while_a_page_link_waits_is_not_left_for_it() {
    let (mut rt, sent, dir, home, first, second) = site_runtime("page-link-superseded");
    let water = dir.join("pages/tags/water/_index.md");
    rt.update(|s, tx| { rubric_app::state::page_link(s, "/posts/the-second/", tx); });
    let req = std::iter::from_fn(|| sent.try_recv().ok()).find(|m| m["method"] == "rubric/pages").expect("asks rubric/pages");
    let text = std::fs::read_to_string(&home).unwrap();
    rt.update(|s, _| rubric_app::state::open_document(s, home.clone(), text));
    tell(&mut rt, Incoming::Response { id: req["id"].as_i64().unwrap(), result: Ok(pages_with_urls(&home, &first, &second, &water)) });
    assert_eq!(rt.state.path, home, "the drawer's pick stays");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn another_site_starts_with_no_page_address_or_waiting_link() {
    let (mut rt, _sent, dir, _home, _first, _second) = site_runtime("page-link-site-a");
    rt.update(|s, tx| {
        rubric_app::state::page_loaded(s, "http://127.0.0.1:1415/posts/first/");
        rubric_app::state::page_link(s, "/posts/the-second/", tx);
    });
    assert!(rt.state.page_at.is_some() && rt.state.link_pending.is_some());
    let other = std::env::temp_dir().join(format!("rubric-app-page-link-site-b-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&other);
    std::fs::create_dir_all(other.join("pages/posts")).unwrap();
    std::fs::write(other.join("rubric.md"), "").unwrap();
    rt.update(|s, tx| assert!(rubric_app::sites::switch_to_site(s, other.clone(), tx)));
    assert_eq!(rt.state.page_at, None);
    assert_eq!(rt.state.link_pending, None);
    std::fs::remove_dir_all(&dir).unwrap();
    std::fs::remove_dir_all(&other).unwrap();
}

const FIGURE: &str = "before\n::: figure\n![A plate](/images/plate.jpg)\n:::\nafter";

fn figure(alter: Value) -> Value {
    json!({ "name": "figure", "kind": "catalog", "close": 3,
        "settings": [ { "name": "width", "type": "choice", "values": ["prose", "wide", "full"], "default": "prose" } ],
        "look": [], "alter": alter })
}

#[test]
fn alter_image_sends_its_mode_and_words_and_the_status_line_counts_while_it_runs() {
    let (mut rt, sent) = part_menu(FIGURE, 1, figure(json!({ "status": "none", "photo": false, "takes": 0, "take": 0 })), json!({ "words": "A figure", "of": "figure", "catalog": true }));
    rt.update(|s, _| { s.panels[0].focus("alter"); });
    press(&mut rt, Key::Enter);
    rt.frame(1.0 / 60.0);
    assert_eq!(top(&rt).as_deref(), Some("alter"));
    // No Antigravity: Motion first. Right moves to Vector.
    let mode = |rt: &Runtime<State>| rt.state.panels[1].rows.iter().find_map(|r| match r { rubric_app::panel::Row::Seg { id, on, .. } if id == "alter-mode" => Some(*on), _ => None });
    assert_eq!(mode(&rt), Some(1));
    rt.ime(Ime::Commit("steam rising".into()));
    rt.frame(1.0 / 60.0);
    press(&mut rt, Key::Enter);
    let asked = requests(&sent, "rubric/alter");
    assert_eq!(asked.len(), 1, "{asked:?}");
    let p = &asked[0]["params"];
    assert_eq!((p["action"].as_str(), p["mode"].as_str(), p["prompt"].as_str(), p["line"].as_u64()), (Some("build"), Some("motion"), Some("steam rising"), Some(1)));
    assert!(rt.state.panels.is_empty(), "the menu closes as it starts");
    // The server's note on the line: the status line counts from its start.
    let started = rubric_app::draft::now_ms() - 72_000;
    diagnostics(&mut rt, json!([{ "source": "rubric", "code": "altering", "range": { "start": { "line": 1, "character": 0 } }, "data": { "started": started } }]));
    assert_eq!(rt.state.altering, [(1, started)]);
    rt.frame(1.0 / 60.0);
    let said = rubric_app::draft::line(&rt.state).expect("the status line says it");
    assert!(said.label.contains("1:1"), "{}", said.label);
}

#[test]
fn a_ready_take_switches_and_keep_puts_the_servers_line_in_place() {
    let ready = json!({ "status": "ready", "photo": true, "takes": 2, "take": 2, "of": "plate" });
    let (mut rt, sent) = part_menu(FIGURE, 1, figure(ready), json!({ "words": "A figure", "of": "figure", "catalog": true }));
    rt.update(|s, _| { s.panels[0].focus("alter-take"); });
    press(&mut rt, Key::Left);
    let take = requests(&sent, "rubric/alter");
    assert_eq!((take[0]["params"]["action"].as_str(), take[0]["params"]["to"].as_u64()), (Some("take"), Some(1)));
    rt.update(|s, _| { s.panels[0].focus("alter-keep-new"); });
    press(&mut rt, Key::Enter);
    let keep = requests(&sent, "rubric/alter");
    assert_eq!((keep[0]["params"]["action"].as_str(), keep[0]["params"]["asNew"].as_bool()), (Some("keep"), Some(true)));
    answer(&mut rt, &keep[0], json!({ "replace": "::: figure media=plate-steam", "name": "plate-steam", "view": { "status": "none", "takes": 0, "take": 0 } }));
    assert_eq!(rt.state.edit.text, "before\n::: figure media=plate-steam\n![A plate](/images/plate.jpg)\n:::\nafter");
}

#[test]
fn drafting_and_altering_loaders_spin_and_rest_when_done() {
    let mut rt = runtime(FIGURE, 8);
    // Altering spins the gutter and status-bar loaders continuously.
    let started = rubric_app::draft::now_ms() - 5_000;
    diagnostics(&mut rt, json!([{ "source": "rubric", "code": "altering", "range": { "start": { "line": 1, "character": 0 } }, "data": { "started": started } }]));
    rt.frame(1.0 / 60.0);
    assert!(rt.animating, "altering loader must animate");
    let phase_at = |rt: &Runtime<State>, key: &str| {
        let mut elems = Vec::new();
        rt.motion_elements(&mut elems);
        elems.into_iter().find(|e| rt.element_path(e.id).and_then(|(_, k)| k) == Some(key)).map(|e| e.loop_phase)
    };
    let p0 = phase_at(&rt, "draft-edge-spin-1").expect("gutter spinner present");
    rt.frame(0.25);
    let p1 = phase_at(&rt, "draft-edge-spin-1").expect("gutter spinner still present");
    assert!((p1 - p0).abs() > 0.1, "spinner phase must advance: {p0} -> {p1}");

    // Clearing the altering note stops the spinner and lets the runtime rest.
    diagnostics(&mut rt, json!([]));
    for _ in 0..120 {
        rt.frame(1.0 / 60.0);
    }
    assert!(!rt.animating, "runtime must rest once altering finishes");
}

#[test]
fn ready_and_failed_image_alterations_signal_in_gutter_and_status_line() {
    let (mut rt, sent) = on_line(FIGURE, 1);
    // Ready alteration: solid accent gutter bar, Ready + Keep + More, and Keep sends rubric/alter keep.
    diagnostics(&mut rt, json!([{ "source": "rubric", "code": "alter-ready", "range": { "start": { "line": 1, "character": 0 } }, "data": { "takes": 1 } }]));
    rt.frame(1.0 / 60.0);
    assert!(rt.elements().into_iter().any(|e| e.key.as_deref() == Some("draft-edge-1")), "gutter bar must show for alter-ready");
    let said = rubric_app::draft::line(&rt.state).expect("status line says Ready");
    assert_eq!(said.label, "Ready");
    assert_eq!(said.actions.iter().map(|(l, _)| l.as_str()).collect::<Vec<_>>(), ["Keep", "More"]);
    rt.key(KeyEvent { key: Key::Enter, mods: Mods { cmd: true, ..Mods::default() } });
    rt.frame(1.0 / 60.0);
    let kept = requests(&sent, "rubric/alter");
    assert_eq!(kept.len(), 1, "{kept:?}");
    assert_eq!(kept[0]["params"]["action"].as_str(), Some("keep"));

    // Failed alteration: fail gutter bar + Retry sends rubric/alter reroll.
    diagnostics(&mut rt, json!([{ "source": "rubric", "code": "alter-failed", "range": { "start": { "line": 1, "character": 0 } }, "data": { "message": "script timed out" } }]));
    rt.frame(1.0 / 60.0);
    let said = rubric_app::draft::line(&rt.state).expect("status line says Failed");
    assert_eq!(said.label, "Failed");
    assert_eq!(said.fact, "Script timed out");
    rt.key(KeyEvent { key: Key::Command('r'), mods: Mods { cmd: true, ..Mods::default() } });
    rt.frame(1.0 / 60.0);
    let retry = requests(&sent, "rubric/alter");
    assert_eq!(retry.len(), 1, "{retry:?}");
    assert_eq!(retry[0]["params"]["action"].as_str(), Some("reroll"));
}

#[test]
fn vim_mode_copies_to_and_pastes_from_the_system_clipboard() {
    let mut rt = vim_runtime("alpha\nbeta\ngamma", 0);
    let clip = rune::clipboard::memory();
    rt.use_clipboard(&clip);
    rt.frame(1.0 / 60.0);

    // `yy` in Normal mode copies the line to the OS clipboard.
    typed_keys(&mut rt, "yy");
    rt.frame(1.0 / 60.0);
    assert_eq!(clip.text().as_deref().map(String::as_str), Some("alpha\n"));

    // External clipboard text pastes via `p` in Normal mode.
    clip.set_text("from outside");
    typed_keys(&mut rt, "p");
    rt.frame(1.0 / 60.0);
    assert!(rt.state.edit.text.contains("from outside"), "{}", rt.state.edit.text);

    // Ctrl+V pastes in Normal mode even though the editor is read_only outside Insert.
    clip.set_text("CMD_PASTE ");
    rt.state.edit.set_caret(0);
    rt.key(KeyEvent { key: Key::Command('v'), mods: Mods { ctrl: true, ..Mods::default() } });
    rt.frame(1.0 / 60.0);
    rt.frame(1.0 / 60.0);
    assert!(rt.state.edit.text.starts_with("CMD_PASTE "), "{}", rt.state.edit.text);

    // Visual selection + Ctrl+C copies out to OS clipboard.
    rt.state.edit.set_caret(0);
    typed_keys(&mut rt, "ve");
    rt.key(KeyEvent { key: Key::Command('c'), mods: Mods { ctrl: true, ..Mods::default() } });
    rt.frame(1.0 / 60.0);
    assert_eq!(clip.text().as_deref().map(String::as_str), Some("CMD_PASTE"));

    // Visual selection + Ctrl+X cuts to OS clipboard.
    rt.key(KeyEvent { key: Key::Command('x'), mods: Mods { ctrl: true, ..Mods::default() } });
    rt.frame(1.0 / 60.0);
    assert_eq!(clip.text().as_deref().map(String::as_str), Some("CMD_PASTE"));
    assert!(!rt.state.edit.text.starts_with("CMD_PASTE"), "{}", rt.state.edit.text);
}

#[test]
fn a_local_decision_model_in_settings_is_kept_sent_to_the_server_and_asks_for_no_jev_key() {
    let dir = first_run_dir("decider-local");
    let cfg = dir.join("cfg");
    std::fs::create_dir_all(&cfg).unwrap();
    let mut st = settings_runtime(&cfg, false);
    let said = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let w = said.clone();
    st.update(move |s, _| s.on_decider = Some(Box::new(move |local| w.lock().unwrap().push(local))));
    assert!(st.find("settings-key-row").is_some(), "SaaS has its Jev key");
    click_settings(&mut st, "settings-decider-local");
    assert_eq!(*said.lock().unwrap(), [true]);
    assert!(rubric_app::settings::load_app_settings(&cfg).decider_local, "kept in app.json");
    assert!(st.find("settings-key-row").is_none(), "no Jev key with Local");
    click_settings(&mut st, "settings-decider-saas");
    assert!(st.find("settings-key-row").is_some());
    click_settings(&mut st, "settings-decider-local");
    assert_eq!(*said.lock().unwrap(), [true, false, true]);

    // The next session sends Local on connect, and no key sheet or No Jev key comes up.
    let post = dir.join("pages/posts/a.md");
    std::fs::create_dir_all(post.parent().unwrap()).unwrap();
    std::fs::write(&post, "---\ntitle: First\n---\n\nHello world.\n").unwrap();
    let (client, sent) = rubric_app::lsp::Client::recording();
    let mut s = State::open(post.clone(), std::fs::read_to_string(&post).unwrap());
    rubric_app::state::set_look(&mut s, rubric_app::theme::Look::load(Some(cfg.clone()), None, None));
    rubric_app::state::load_saved_settings(&mut s, Some(&cfg));
    rubric_app::state::connected(&mut s, client);
    let (mut jev_id, mut decider) = (None, None);
    while let Ok(m) = sent.try_recv() {
        if m["method"] == "rubric/jevKey" {
            jev_id = m["id"].as_i64();
        }
        if m["method"] == "rubric/decider" {
            decider = Some((m["id"].as_i64().unwrap(), m["params"]["decider"].clone()));
        }
    }
    let (decider_id, asked) = decider.expect("rubric/decider sent on connect");
    assert_eq!(asked, json!("local"));
    rubric_app::state::incoming(&mut s, Incoming::Response { id: jev_id.unwrap(), result: Ok(json!({ "source": "none" })) });
    assert!(s.jev_key_sheet.is_none(), "no key sheet with Local");
    assert!(rubric_app::draft::line(&s).is_none(), "no No Jev key with Local");

    // A server without the local model says so, and Settings shows it.
    rubric_app::state::incoming(&mut s, Incoming::Response { id: decider_id, result: Ok(json!({ "decider": "jev", "missing": true })) });
    assert!(rubric_app::state::settings_snapshot(&s).decider_missing);

    // Back to Jev: the server is told.
    rubric_app::state::set_decider(&mut s, false);
    let mut back = None;
    while let Ok(m) = sent.try_recv() {
        if m["method"] == "rubric/decider" {
            back = Some(m["params"]["decider"].clone());
        }
    }
    assert_eq!(back, Some(json!("jev")));
    let _ = std::fs::remove_dir_all(dir);
}

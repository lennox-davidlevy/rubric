//! The surfaces at the writing's lines (sitting 3 of the interface pass): a problem's tip under
//! its word, the settings offered as a setting is typed, and a draft's status at its line. In
//! Rune's headless runtime with a recording client: no window, no server.

use std::path::PathBuf;
use std::sync::mpsc::Receiver;

use rune::{Env, Key, KeyEvent, Mods, Runtime};
use rubric_app::lsp::Incoming;
use rubric_app::state::State;
use serde_json::{Value, json};

fn runtime(text: &str, caret: usize, size: (f32, f32)) -> (Runtime<State>, Receiver<Value>) {
    let mut s = State::open(PathBuf::from("/nonexistent/post.md"), text.to_string());
    s.edit.set_caret(caret);
    s.width = size.0;
    s.height = size.1;
    let mut rt = Runtime::with_text(s, rubric_app::view, size, Env::new(false, 1.0), rubric_app::fonts::text_system());
    rt.on_key = Some(rubric_app::editor::window_key);
    let (client, sent) = rubric_app::lsp::Client::recording();
    rubric_app::state::connected(&mut rt.state, client);
    rt.frame(0.0);
    while sent.try_recv().is_ok() {}
    (rt, sent)
}

fn press(rt: &mut Runtime<State>, key: Key) {
    rt.key(KeyEvent { key, mods: Mods::default() });
    rt.frame(1.0 / 60.0);
}

fn typed(rt: &mut Runtime<State>, t: &str) {
    for c in t.chars() {
        press(rt, Key::Text(c.to_string()));
    }
}

fn caret_to(rt: &mut Runtime<State>, at: usize) {
    rt.update(move |s, _| {
        s.edit.set_caret(at);
        rubric_app::state::moved(s);
    });
    rt.frame(1.0 / 60.0);
}

fn click(rt: &mut Runtime<State>, key: &str) {
    for _ in 0..10 {
        rt.frame(1.0 / 60.0);
    }
    let (x, y) = rt.find(key).unwrap_or_else(|| panic!("{key} is drawn"));
    rt.pointer_move(x, y);
    rt.frame(1.0 / 60.0);
    rt.pointer_down(x, y);
    rt.frame(1.0 / 60.0);
    rt.pointer_up(x, y);
    rt.frame(1.0 / 60.0);
}

fn answer(rt: &mut Runtime<State>, id: i64, v: Value) {
    rt.update(move |s, _| {
        rubric_app::state::incoming(s, Incoming::Response { id, result: Ok(v) });
    });
    rt.frame(1.0 / 60.0);
}

fn tell(rt: &mut Runtime<State>, diagnostics: Value) {
    let uri = rt.state.uri.clone();
    let version = rt.state.version;
    rt.update(move |s, _| {
        rubric_app::state::incoming(s, Incoming::Notification {
            method: "textDocument/publishDiagnostics".into(),
            params: json!({ "uri": uri, "version": version, "diagnostics": diagnostics }),
        });
    });
    rt.frame(1.0 / 60.0);
}

/// The requests sent for `method`.
fn sent_of(sent: &Receiver<Value>, method: &str) -> Vec<Value> {
    std::iter::from_fn(|| sent.try_recv().ok()).filter(|m| m["method"] == method).collect()
}

fn top(rt: &Runtime<State>) -> Option<String> {
    rt.state.panels.last().map(|p| p.id.clone())
}

fn rows(rt: &Runtime<State>, depth: usize) -> Vec<String> {
    rt.state.panels.get(depth).map(|p| p.rows.iter().filter_map(|r| r.id().map(str::to_string)).collect()).unwrap_or_default()
}

// --- The problem at the word ---

const PROBLEM: &str = "::: quote color=red\nWords.\n:::\n";

fn unknown_color(rt: &mut Runtime<State>) {
    tell(rt, json!([{
        "range": { "start": { "line": 0, "character": 10 }, "end": { "line": 0, "character": 15 } },
        "severity": 2, "code": "unknown-setting", "source": "rubric",
        "message": "quote has no setting \"color\"",
        "data": { "fix": { "title": "Remove color", "range": { "start": { "line": 0, "character": 9 }, "end": { "line": 0, "character": 19 } }, "newText": "" } }
    }]));
}

#[test]
fn on_the_word_tab_takes_the_fix_and_off_it_tab_opens_the_parts_menu() {
    let (mut rt, sent) = runtime(PROBLEM, 12, (1000.0, 700.0));
    unknown_color(&mut rt);
    assert_eq!(top(&rt).as_deref(), Some("problem"), "the tip opens by itself");
    assert_eq!(rows(&rt, 0), ["fix"]);
    press(&mut rt, Key::Tab);
    assert_eq!(rt.state.edit.text, "::: quote\nWords.\n:::\n", "Tab took the fix");

    let (mut rt, sent2) = runtime(PROBLEM, 12, (1000.0, 700.0));
    drop(sent);
    unknown_color(&mut rt);
    // On the part's name, the same line: no tip, and Tab asks for the part's menu.
    caret_to(&mut rt, 5);
    assert!(rt.state.panels.is_empty(), "no tip off the word");
    press(&mut rt, Key::Tab);
    assert_eq!(rt.state.edit.text, PROBLEM, "nothing removed");
    assert_eq!(sent_of(&sent2, "rubric/part").len(), 1, "the part's menu is asked for");
}

#[test]
fn tab_on_a_tip_with_no_fix_opens_the_parts_menu() {
    let (mut rt, sent) = runtime(PROBLEM, 12, (1000.0, 700.0));
    tell(&mut rt, json!([{
        "range": { "start": { "line": 0, "character": 10 }, "end": { "line": 0, "character": 15 } },
        "severity": 3, "code": "unknown-setting", "source": "rubric", "message": "quote has no setting \"color\""
    }]));
    assert_eq!(top(&rt).as_deref(), Some("problem"));
    assert!(rows(&rt, 0).is_empty(), "nothing to fix");
    while sent.try_recv().is_ok() {}
    press(&mut rt, Key::Tab);
    assert_eq!(rt.state.edit.text, PROBLEM, "Tab typed nothing");
    assert_eq!(sent_of(&sent, "rubric/part").len(), 1, "the part's menu is asked for");
}

#[test]
fn with_the_tip_showing_typed_keys_and_arrows_are_the_writings() {
    let (mut rt, _sent) = runtime(PROBLEM, 12, (1000.0, 700.0));
    unknown_color(&mut rt);
    assert_eq!(top(&rt).as_deref(), Some("problem"));
    press(&mut rt, Key::Text("x".into()));
    assert_eq!(rt.state.edit.text, "::: quote coxlor=red\nWords.\n:::\n", "the letter went in at the caret");
    assert_eq!(rt.state.edit.range(), (13, 13));

    let (mut rt, _sent) = runtime(PROBLEM, 12, (1000.0, 700.0));
    unknown_color(&mut rt);
    press(&mut rt, Key::Down);
    rt.update(|s, _| {
        rubric_app::state::moved(s);
    });
    assert_eq!(rubric_app::position::line_char(&rt.state.edit.text, rt.state.edit.focus).0, 1, "Down moved the caret");
    assert!(rt.state.panels.is_empty(), "the tip closed as the caret left");
    assert_eq!(rt.state.edit.text, PROBLEM);
}

#[test]
fn esc_closes_the_tip_until_the_caret_moves() {
    let (mut rt, _sent) = runtime(PROBLEM, 12, (1000.0, 700.0));
    unknown_color(&mut rt);
    press(&mut rt, Key::Escape);
    assert!(rt.state.panels.is_empty());
    unknown_color(&mut rt);
    assert!(rt.state.panels.is_empty(), "an answer at the same place does not bring it back");
    caret_to(&mut rt, 13);
    assert_eq!(top(&rt).as_deref(), Some("problem"));
}

// --- The settings as one is typed ---

const QUOTE: &str = "before\n::: quote\nWords.\n:::\n";

fn quote_part() -> Value {
    json!({ "name": "quote", "kind": "catalog", "uses": { "blocks": 1, "pages": 1 }, "close": 3,
        "settings": [
            { "name": "size", "type": "choice", "values": ["normal", "large"], "default": "normal" },
            { "name": "align", "type": "choice", "values": ["left", "center"], "default": "left" },
            { "name": "cite", "type": "text" }
        ],
        "look": [{ "name": "shadow", "type": "choice", "values": ["none", "soft", "deep"], "default": "none" }] })
}

/// `::: quote` with the caret at its end, a space typed and the part's settings answered.
fn after_space() -> (Runtime<State>, Receiver<Value>) {
    let at = "before\n::: quote".len();
    let (mut rt, sent) = runtime(QUOTE, at, (1000.0, 700.0));
    press(&mut rt, Key::Text(" ".into()));
    let asked = sent_of(&sent, "rubric/part");
    assert_eq!(asked.len(), 1, "a space after a part's name asks for its settings once");
    assert_eq!(asked[0]["params"]["line"], 1);
    answer(&mut rt, asked[0]["id"].as_i64().unwrap(), quote_part());
    (rt, sent)
}

/// `line` after `before`, with the caret at its end and the server's problem `code` over the
/// columns `from..to`; the part's settings are asked for and answered.
fn typed_with_problem(line: &str, code: &str, from: usize, to: usize) -> Runtime<State> {
    let text = format!("before\n{line}\nWords.\n:::\n");
    let (mut rt, sent) = runtime(&text, "before\n".len() + line.len(), (1000.0, 700.0));
    tell(&mut rt, json!([{
        "range": { "start": { "line": 1, "character": from }, "end": { "line": 1, "character": to } },
        "severity": 2, "code": code, "source": "rubric", "message": "Incomplete setting (key=value)"
    }]));
    assert_ne!(top(&rt).as_deref(), Some("problem"), "{line}: the problem waits for the settings");
    let asked = sent_of(&sent, "rubric/part");
    assert_eq!(asked.len(), 1, "{line}");
    answer(&mut rt, asked[0]["id"].as_i64().unwrap(), quote_part());
    rt
}

#[test]
fn a_setting_being_typed_is_completed_over_the_problem_the_server_marks_on_it() {
    let rt = typed_with_problem("::: quote size=large ci", "unfinished-setting", 0, 23);
    assert_eq!((top(&rt).as_deref(), rows(&rt, 0)), (Some("complete"), vec!["set:cite".to_string()]));

    let rt = typed_with_problem("::: quote size=", "unfinished-setting", 0, 15);
    assert_eq!((top(&rt).as_deref(), rows(&rt, 1)), (Some("complete-values"), vec!["normal".to_string(), "large".to_string()]));

    let rt = typed_with_problem("::: quote size=l", "value-not-allowed", 15, 16);
    assert_eq!((top(&rt).as_deref(), rows(&rt, 1)), (Some("complete-values"), vec!["large".to_string()]));

    // A value no value starts with: the problem shows.
    let rt = typed_with_problem("::: quote size=huge", "value-not-allowed", 15, 19);
    assert_eq!(top(&rt).as_deref(), Some("problem"));
}

#[test]
fn after_a_space_the_settings_show_and_typing_narrows_them_with_no_more_asking() {
    let (mut rt, sent) = after_space();
    assert_eq!(top(&rt).as_deref(), Some("complete"));
    assert_eq!(rows(&rt, 0), ["set:size", "set:align", "set:cite", "set:shadow"]);
    typed(&mut rt, "si");
    assert_eq!(rt.state.edit.text, "before\n::: quote si\nWords.\n:::\n", "typing reached the writing");
    assert_eq!(rows(&rt, 0), ["set:size"]);
    press(&mut rt, Key::Backspace);
    assert_eq!(rows(&rt, 0), ["set:size", "set:shadow"], "Backspace widens the list");
    assert!(sent_of(&sent, "rubric/part").is_empty(), "narrowed here, not asked again");
}

#[test]
fn a_variant_on_the_line_shows_the_settings_it_adds_not_the_parts_alone() {
    let (mut rt, sent) = after_space();
    typed(&mut rt, "variant=worn ");
    let asked = sent_of(&sent, "rubric/part");
    assert_eq!(asked.len(), 1, "the variant's settings are asked for");
    let mut worn = quote_part();
    worn["settings"].as_array_mut().unwrap().push(json!({ "name": "wear", "type": "choice", "values": ["new", "used"], "default": "new" }));
    answer(&mut rt, asked[0]["id"].as_i64().unwrap(), worn);
    assert!(rows(&rt, 0).contains(&"set:wear".to_string()), "{:?}", rows(&rt, 0));
}

#[test]
fn a_value_chosen_leaves_the_setting_on_the_line_once() {
    let (mut rt, sent) = after_space();
    typed(&mut rt, "si");
    press(&mut rt, Key::Right);
    assert_eq!(top(&rt).as_deref(), Some("complete-values"), "Right opens the values beside");
    assert_eq!(rows(&rt, 1), ["normal", "large"]);
    press(&mut rt, Key::Down);
    press(&mut rt, Key::Enter);
    let set = sent_of(&sent, "rubric/part");
    assert_eq!(set.len(), 1);
    assert_eq!(set[0]["params"]["set"], json!({ "name": "size", "value": "large" }));
    // The server writes the line with `si` left out.
    answer(&mut rt, set[0]["id"].as_i64().unwrap(), json!({ "replace": "::: quote size=large" }));
    assert_eq!(rt.state.edit.text, "before\n::: quote size=large\nWords.\n:::\n");
    assert_eq!(rt.state.edit.text.matches("size=").count(), 1);
    assert!(rt.state.panels.is_empty(), "nothing more offered for a whole value");
}

#[test]
fn with_its_equals_typed_a_setting_still_offers_its_values() {
    let (mut rt, sent) = after_space();
    typed(&mut rt, "size=");
    assert_eq!(rt.state.panels.len(), 2);
    assert_eq!(rows(&rt, 1), ["normal", "large"]);
    typed(&mut rt, "l");
    assert_eq!(rows(&rt, 1), ["large"]);
    assert!(sent_of(&sent, "rubric/part").is_empty());

    // A line already reading `::: quote size=` when the caret comes to it.
    let text = "::: quote size=\n:::\n";
    let (mut rt, sent) = runtime(text, 0, (1000.0, 700.0));
    caret_to(&mut rt, "::: quote size=".len());
    let asked = sent_of(&sent, "rubric/part");
    assert_eq!(asked.len(), 1);
    answer(&mut rt, asked[0]["id"].as_i64().unwrap(), quote_part());
    assert_eq!(rows(&rt, 1), ["normal", "large"]);
}

#[test]
fn return_on_a_text_setting_types_its_key_and_esc_closes_the_list() {
    let (mut rt, _sent) = after_space();
    typed(&mut rt, "ci");
    press(&mut rt, Key::Enter);
    assert_eq!(rt.state.edit.text, "before\n::: quote cite=\nWords.\n:::\n");
    assert_eq!(rt.state.edit.range().1, "before\n::: quote cite=".len());

    let (mut rt, _sent) = after_space();
    press(&mut rt, Key::Escape);
    assert!(rt.state.panels.is_empty());
    typed(&mut rt, "s");
    assert_eq!(top(&rt).as_deref(), Some("complete"), "typing on opens it again");
}

#[test]
fn a_line_that_places_no_part_is_asked_about_once() {
    let text = "::: a\n:::\n";
    let (mut rt, sent) = runtime(text, "::: a".len(), (1000.0, 700.0));
    press(&mut rt, Key::Text(" ".into()));
    let asked = sent_of(&sent, "rubric/part");
    assert_eq!(asked.len(), 1);
    answer(&mut rt, asked[0]["id"].as_i64().unwrap(), Value::Null);
    assert!(rt.state.panels.is_empty());
    assert!(rt.state.flash.is_none(), "no answer is no failure");
    typed(&mut rt, "big ");
    assert!(sent_of(&sent, "rubric/part").is_empty(), "the same name is not asked again");
}

#[test]
fn a_malformed_line_or_a_failed_answer_leaves_the_part_known_on_clean_lines() {
    let text = "::: quote bad worse\n:::\n\n::: quote\n:::\n";
    let (mut rt, sent) = runtime(text, "::: quote bad worse".len(), (1000.0, 700.0));
    press(&mut rt, Key::Text(" ".into()));
    let asked = sent_of(&sent, "rubric/part");
    assert_eq!(asked.len(), 1);
    answer(&mut rt, asked[0]["id"].as_i64().unwrap(), Value::Null);

    // A clean line naming the same part asks again, and an error is not kept either.
    let clean = rt.state.edit.text.find("::: quote\n").unwrap() + "::: quote".len();
    caret_to(&mut rt, clean);
    press(&mut rt, Key::Text(" ".into()));
    let asked = sent_of(&sent, "rubric/part");
    assert_eq!(asked.len(), 1, "the malformed line's answer was not kept for quote");
    let id = asked[0]["id"].as_i64().unwrap();
    rt.update(move |s, _| {
        rubric_app::state::incoming(s, Incoming::Response { id, result: Err("busy".into()) });
    });
    rt.frame(1.0 / 60.0);
    assert!(sent_of(&sent, "rubric/part").is_empty(), "a failure is not asked again before the text changes");
    typed(&mut rt, "s");
    let asked = sent_of(&sent, "rubric/part");
    assert_eq!(asked.len(), 1, "the failure was not kept");
    answer(&mut rt, asked[0]["id"].as_i64().unwrap(), quote_part());
    assert_eq!(top(&rt).as_deref(), Some("complete"));
}

// --- A draft's status at its line ---

const NEW: &str = "before\n::: new: a tide clock\n:::\nafter";

fn status(rt: &mut Runtime<State>, code: &str, data: Value) {
    tell(rt, json!([{ "source": "rubric", "code": code, "range": { "start": { "line": 1, "character": 0 } }, "data": data }]));
    for _ in 0..5 {
        rt.frame(1.0 / 60.0);
    }
}

fn actions(sent: &Receiver<Value>) -> Vec<(String, u64)> {
    sent_of(sent, "rubric/draft").iter().map(|m| (m["params"]["action"].as_str().unwrap_or("").to_string(), m["params"]["line"].as_u64().unwrap())).collect()
}

#[test]
fn the_lines_draft_starts_the_draft_and_the_caret_stays() {
    // The caret on `after`, away from the line.
    let at = NEW.len() - 2;
    let (mut rt, sent) = runtime(NEW, at, (1000.0, 700.0));
    for _ in 0..5 {
        rt.frame(1.0 / 60.0);
    }
    click(&mut rt, "draft-line-1-build");
    assert_eq!(actions(&sent), [("build".to_string(), 1)]);
    assert_eq!(rt.state.edit.range(), (at, at), "the caret stayed");
    assert!(rt.elements().into_iter().any(|e| e.key.as_deref() == Some("editor") && e.focused), "the writing kept the keys");
}

#[test]
fn each_action_at_the_line_asks_what_the_menu_asks() {
    let at = NEW.len() - 2;
    for (code, data, id, action) in [
        ("drafting", json!({ "status": "drafting", "started": 0 }), "stop", "stop"),
        ("draft-ready", json!({ "name": "tide-clock" }), "keep", "keep"),
        ("draft-failed", json!({ "message": "timed out" }), "retry", "reroll"),
    ] {
        let (mut rt, sent) = runtime(NEW, at, (1000.0, 700.0));
        status(&mut rt, code, data);
        while sent.try_recv().is_ok() {}
        click(&mut rt, &format!("draft-line-1-{id}"));
        assert_eq!(actions(&sent), [(action.to_string(), 1)], "{id}");
        assert_eq!(rt.state.edit.range(), (at, at), "{id}: the caret stayed");
    }
}

#[test]
fn a_wrapped_new_line_shows_no_status_and_the_bottom_line_still_acts() {
    let long = format!("before\n::: new: {}\n:::\nafter", "a very long description of a tide clock ".repeat(6));
    let at = "before\n::: new: a".len();
    let (mut rt, sent) = runtime(&long, at, (1000.0, 700.0));
    rt.update(|s, tx| rubric_app::state::sync_draft_boxes(s, tx));
    for _ in 0..10 {
        rt.frame(1.0 / 60.0);
    }
    assert!(rt.find("draft-edge-1").is_some(), "the line is a draft's");
    assert!(rt.find("draft-label-1").is_none() && rt.find("draft-line-1-build").is_none(), "no status on a wrapped line");
    click(&mut rt, "status-action");
    assert_eq!(actions(&sent), [("build".to_string(), 1)]);
}

#[test]
fn a_ready_draft_offers_keep_and_its_menu_on_the_bottom_line_and_its_key_still_rerolls() {
    let at = "before\n::: new: a tide".len();
    let (mut rt, sent) = runtime(NEW, at, (1000.0, 700.0));
    status(&mut rt, "draft-ready", json!({ "name": "tide-clock" }));
    while sent.try_recv().is_ok() {}
    click(&mut rt, "status-action");
    assert_eq!(actions(&sent), [("keep".to_string(), 1)]);
    click(&mut rt, "status-action-1");
    assert_eq!(actions(&sent), [(String::new(), 1)], "the line's menu is asked for");
    rt.key(KeyEvent { key: Key::Command('r'), mods: Mods { cmd: true, ..Mods::default() } });
    rt.frame(1.0 / 60.0);
    assert_eq!(actions(&sent), [("reroll".to_string(), 1)]);
}

#[test]
fn the_lines_more_opens_the_drafts_menu_at_its_line() {
    let at = NEW.len() - 2;
    let (mut rt, sent) = runtime(NEW, at, (1000.0, 700.0));
    status(&mut rt, "draft-ready", json!({ "name": "tide-clock" }));
    assert!(rt.find("draft-line-1-reroll").is_none(), "Reroll is in the menu, not on the line");
    while sent.try_recv().is_ok() {}
    click(&mut rt, "draft-line-1-more");
    let look = sent_of(&sent, "rubric/draft");
    assert_eq!(look.len(), 1);
    assert!(look[0]["params"].get("action").is_none() && look[0]["params"]["line"] == 1);
    answer(&mut rt, look[0]["id"].as_i64().unwrap(), json!({ "words": "a tide clock", "status": "ready", "name": "tide-clock" }));
    assert_eq!(rubric_app::draft::caret_line(&rt.state).0, 1, "the caret is on the line the menu is for");
    let menu = rows(&rt, 0);
    assert!(menu.contains(&"reroll".to_string()) && menu.contains(&"notes".to_string()), "{menu:?}");
}

#[test]
fn a_part_kept_asks_for_the_settings_again() {
    let text = format!("{NEW}\n::: quote\n:::\n");
    let at = text.find("::: quote").unwrap() + "::: quote".len();
    let (mut rt, sent) = runtime(&text, at, (1000.0, 700.0));
    press(&mut rt, Key::Text(" ".into()));
    let asked = sent_of(&sent, "rubric/part");
    assert_eq!(asked.len(), 1);
    answer(&mut rt, asked[0]["id"].as_i64().unwrap(), quote_part());
    assert_eq!(top(&rt).as_deref(), Some("complete"));

    status(&mut rt, "draft-ready", json!({ "name": "tide-clock" }));
    while sent.try_recv().is_ok() {}
    click(&mut rt, "draft-line-1-keep");
    let keep = sent_of(&sent, "rubric/draft");
    assert_eq!(keep.len(), 1);
    answer(&mut rt, keep[0]["id"].as_i64().unwrap(), json!({ "replace": "::: tide-clock", "part": { "name": "tide-clock" } }));
    assert!(rt.state.edit.text.contains("::: tide-clock"), "the keep went in");
    assert_eq!(sent_of(&sent, "rubric/part").len(), 1, "quote's settings are asked for again");
}

#[test]
fn a_new_line_typed_letter_by_letter_shows_its_status_and_a_ready_draft_shows_at_once() {
    let (mut rt, _sent) = runtime("::: \n:::\n", "::: ".len(), (1000.0, 700.0));
    for c in "new: a tide clock".chars() {
        rt.ime(rune::Ime::Commit(c.to_string()));
        rt.frame(1.0 / 60.0);
    }
    for _ in 0..3 {
        rt.frame(1.0 / 60.0);
    }
    assert!(rt.state.draft_boxes.get(&0).is_some_and(|b| !b.wrapped), "the line is measured unwrapped");
    assert!(rt.find("draft-line-0-build").is_some(), "Draft shows with no key after the last letter");

    let at = |rt: &mut Runtime<State>, code: &str, data: Value| {
        let uri = rt.state.uri.clone();
        let version = rt.state.version;
        rt.update(move |s, _| {
            rubric_app::state::incoming(s, Incoming::Notification {
                method: "textDocument/publishDiagnostics".into(),
                params: json!({ "uri": uri, "version": version, "diagnostics": [{ "source": "rubric", "code": code, "range": { "start": { "line": 0, "character": 0 } }, "data": data }] }),
            });
        });
        rt.frame(1.0 / 60.0);
    };
    at(&mut rt, "drafting", json!({ "status": "drafting", "started": 0 }));
    assert!(rt.find("draft-line-0-stop").is_some(), "Drafting on the frame it arrives");
    at(&mut rt, "draft-ready", json!({ "name": "tide-clock" }));
    assert!(rt.find("draft-line-0-keep").is_some() && rt.find("draft-line-0-more").is_some(), "Ready on the frame it arrives");
}

#[test]
fn typing_a_bare_opener_does_not_flash_stray_closer_until_the_caret_leaves_the_line() {
    let (mut rt, _sent) = runtime("Hello\n\n", "Hello\n\n".len(), (900.0, 600.0));
    typed(&mut rt, ":::");
    tell(&mut rt, json!([{
        "source": "rubric",
        "code": "stray-closer",
        "message": "No open block for :::",
        "range": { "start": { "line": 2, "character": 0 }, "end": { "line": 2, "character": 3 } },
        "data": { "fix": { "title": "Remove :::", "newText": "", "range": { "start": { "line": 2, "character": 0 }, "end": { "line": 2, "character": 3 } } } },
    }]));
    assert!(top(&rt).is_none(), "typing ::: must not pop up No open block for :::");
    assert!(rubric_app::problems::caret_problem(&rt.state).is_none());
    assert!(!rt.state.spans.iter().any(|sp| sp.underline.is_some()), "typing ::: must not underline it");

    // Moving off the line reveals the stray closer, and returning shows its tip + fix.
    caret_to(&mut rt, 0);
    assert!(rt.state.problems_typing_line.is_none());
    assert!(rt.state.spans.iter().any(|sp| sp.underline.is_some()), "leaving bare ::: behind underlines it");
    caret_to(&mut rt, "Hello\n\n:::".len());
    assert_eq!(top(&rt).as_deref(), Some(rubric_app::inline::PROBLEM));
    assert_eq!(rows(&rt, 0), vec!["fix"]);
}

#[test]
fn rubric_scope_label_hides_while_its_line_shows_draft_status() {
    let dir = std::env::temp_dir().join(format!("rubric-inline-scope-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let rubric_path = dir.join("rubric.md");
    let body = "::: header\n\n::: footer : make o's look like cookies\n:::\n";
    std::fs::write(&rubric_path, body).unwrap();
    let (mut rt, _sent) = runtime(body, 0, (1100.0, 700.0));
    rt.update(|s, _| {
        s.current_site = Some(dir.clone());
        s.path = rubric_path.clone();
        s.post = rubric_app::post::Post::Rubric;
        s.rubric.view = rubric_app::rubric::View::Text;
        s.rubric.frame = rubric_app::rubric::Frame::parse(&json!({
            "page": [
                { "name": "header", "label": "Header", "on": true, "line": 0 },
                { "name": "footer", "label": "Footer", "on": true, "line": 2 },
            ],
            "post": [],
        }));
        s.version += 1;
    });
    rt.frame(1.0 / 60.0);
    rt.update(|s, tx| {
        s.version += 1;
        rubric_app::rubric::sync_boxes(s, tx);
    });
    for _ in 0..3 {
        rt.frame(1.0 / 60.0);
    }
    assert!(rt.find("rubric-scope-line-0").is_some());
    assert!(rt.find("rubric-scope-line-2").is_some());

    let uri = rt.state.uri.clone();
    let version = rt.state.version;
    let started = rt.state.now_ms;
    rt.update(move |s, tx| {
        rubric_app::state::incoming(s, Incoming::Notification {
            method: "textDocument/publishDiagnostics".into(),
            params: json!({
                "uri": uri,
                "version": version,
                "diagnostics": [{
                    "source": "rubric",
                    "code": "drafting",
                    "range": { "start": { "line": 2, "character": 0 } },
                    "data": { "status": "drafting", "started": started },
                }],
            }),
        });
        rubric_app::state::sync_draft_boxes(s, tx);
    });
    for _ in 0..3 {
        rt.frame(1.0 / 60.0);
    }
    assert!(rt.find("rubric-scope-line-0").is_some(), "non-drafting header keeps its scope label");
    assert!(rt.find("rubric-scope-line-2").is_none(), "drafting footer hides its scope label so it never overlaps Drafting");
    assert!(rt.find("draft-line-2-stop").is_some(), "drafting footer shows Stop");
    let _ = std::fs::remove_dir_all(dir);
}

// --- A misspelled word ---

/// The writing checked (as the worker would answer), with the caret's word's suggestions in.
fn spelled(text: &str, caret: usize) -> (Runtime<State>, Receiver<Value>) {
    let (mut rt, sent) = runtime(text, caret, (1000.0, 700.0));
    rt.update(|s, _| {
        rubric_app::spell::check_now(s);
        rubric_app::spell::suggest_now(s);
    });
    rt.frame(1.0 / 60.0);
    (rt, sent)
}

/// The words underlined in the writing.
fn underlined(rt: &Runtime<State>) -> Vec<String> {
    let s = &rt.state;
    s.spans.iter().filter(|sp| sp.underline.is_some()).map(|sp| s.edit.text[sp.start as usize..sp.end as usize].to_string()).collect()
}

fn undo(rt: &mut Runtime<State>) {
    rt.key(KeyEvent { key: Key::Command('z'), mods: Mods { cmd: true, ..Mods::default() } });
    rt.frame(1.0 / 60.0);
}

const SPELT: &str = "We recieve it.\nMore here.\n";

#[test]
fn a_misspelled_word_is_underlined_but_not_while_it_is_typed() {
    let (mut rt, _sent) = spelled("", 0);
    typed(&mut rt, "We recieve");
    rt.update(|s, _| rubric_app::spell::check_now(s));
    assert!(underlined(&rt).is_empty(), "the word being typed");
    typed(&mut rt, " it");
    rt.update(|s, _| rubric_app::spell::check_now(s));
    assert_eq!(underlined(&rt), ["recieve"]);
}

#[test]
fn on_the_word_its_suggestions_and_add_word_show_once_they_come() {
    let (mut rt, _sent) = spelled(SPELT, 0);
    assert!(rt.state.panels.is_empty(), "off the word");
    caret_to(&mut rt, 5);
    assert!(rt.state.panels.is_empty(), "not before its suggestions");
    rt.update(|s, _| rubric_app::spell::suggest_now(s));
    rt.frame(1.0 / 60.0);
    assert_eq!(top(&rt).as_deref(), Some("spell"));
    let ids = rows(&rt, 0);
    assert_eq!(ids.first().map(String::as_str), Some("use:0"));
    assert_eq!(ids.last().map(String::as_str), Some("add"));
    assert!(ids.len() <= 4);
}

fn ctrl(rt: &mut Runtime<State>, c: char) {
    rt.key(KeyEvent { key: Key::Command(c), mods: Mods { cmd: true, ctrl: true, ..Mods::default() } });
    rt.frame(1.0 / 60.0);
}

fn shift_tab(rt: &mut Runtime<State>) {
    rt.key(KeyEvent { key: Key::Tab, mods: Mods { shift: true, ..Mods::default() } });
    rt.frame(1.0 / 60.0);
}

fn active(rt: &Runtime<State>) -> Option<String> {
    rt.state.panels.last().and_then(|p| p.active_id()).map(str::to_string)
}

#[test]
fn enter_takes_the_active_suggestion_as_one_undo() {
    let (mut rt, _sent) = spelled(SPELT, 5);
    assert_eq!(active(&rt).as_deref(), Some("use:0"));
    press(&mut rt, Key::Enter);
    assert_eq!(rt.state.edit.text, "We receive it.\nMore here.\n");
    assert_eq!(rt.state.edit.range(), (10, 10), "the caret after the word");
    assert!(underlined(&rt).is_empty());
    undo(&mut rt);
    assert_eq!(rt.state.edit.text, SPELT);
}

#[test]
fn tab_and_shift_tab_cycle_the_rows_and_wrap() {
    let (mut rt, _sent) = spelled(SPELT, 5);
    let ids = rows(&rt, 0);
    let last = ids.last().cloned();
    assert_eq!(last.as_deref(), Some("add"));
    for id in &ids[1..] {
        press(&mut rt, Key::Tab);
        assert_eq!(active(&rt).as_ref(), Some(id));
    }
    press(&mut rt, Key::Tab);
    assert_eq!(active(&rt).as_deref(), Some("use:0"), "from Add word back to the top");
    shift_tab(&mut rt);
    assert_eq!(active(&rt), last, "from the top up to Add word");
    shift_tab(&mut rt);
    assert_eq!(active(&rt).as_ref(), ids.get(ids.len() - 2));
    assert_eq!(rt.state.edit.text, SPELT, "cycling changes nothing");

    // Enter on the second suggestion takes it.
    let (mut rt, _sent) = spelled(SPELT, 5);
    let second = match &rt.state.panels[0].rows[1] {
        rubric_app::panel::Row::Item(i) => i.label.clone(),
        r => panic!("{r:?}"),
    };
    press(&mut rt, Key::Tab);
    press(&mut rt, Key::Enter);
    assert_eq!(rt.state.edit.text, format!("We {second} it.\nMore here.\n"));
}

#[test]
fn enter_on_add_word_adds_it() {
    let (mut rt, _sent) = spelled(SPELT, 5);
    shift_tab(&mut rt);
    press(&mut rt, Key::Enter);
    assert_eq!(rt.state.edit.text, SPELT);
    assert!(underlined(&rt).is_empty());
    assert!(rt.state.panels.is_empty());
}

#[test]
fn a_click_takes_another_suggestion() {
    let (mut rt, _sent) = spelled(SPELT, 5);
    let second = match &rt.state.panels[0].rows[1] {
        rubric_app::panel::Row::Item(i) => i.label.clone(),
        r => panic!("{r:?}"),
    };
    click(&mut rt, "row-spell-use:1");
    assert_eq!(rt.state.edit.text, format!("We {second} it.\nMore here.\n"));
}

#[test]
fn pressing_a_row_leaves_the_tip_under_its_word() {
    let (mut rt, _sent) = spelled(SPELT, 5);
    for _ in 0..10 {
        rt.frame(1.0 / 60.0);
    }
    let before = rt.find("row-spell-use:0").expect("the tip is drawn");
    let (x, y) = rt.find("row-spell-add").unwrap();
    rt.pointer_move(x, y);
    rt.frame(1.0 / 60.0);
    rt.pointer_down(x, y);
    for _ in 0..3 {
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.find("row-spell-use:0"), Some(before), "the tip stays put while pressed");
    }
    rt.pointer_up(x, y);
    rt.frame(1.0 / 60.0);
    assert!(underlined(&rt).is_empty(), "the press added the word");
}

/// Vim keys on, in Normal, the caret at `at`, the word under it checked.
fn vim_spelled(text: &str, at: usize) -> (Runtime<State>, Receiver<Value>) {
    let (mut rt, sent) = runtime(text, at, (1000.0, 700.0));
    rt.update(move |s, _| {
        rubric_app::state::set_vim(s, true);
        s.edit.set_caret(at);
        rubric_app::state::moved(s);
        rubric_app::spell::check_now(s);
        rubric_app::spell::suggest_now(s);
    });
    rt.frame(1.0 / 60.0);
    assert_eq!(top(&rt).as_deref(), Some("spell"));
    (rt, sent)
}

#[test]
fn in_vim_normal_enter_leaves_the_block_on_the_lines_last_letter_and_u_undoes_it() {
    let text = "We recieve\nMore here.\n";
    let (mut rt, _sent) = vim_spelled(text, 5);
    press(&mut rt, Key::Enter);
    assert_eq!(rt.state.edit.text, "We receive\nMore here.\n");
    assert_eq!(rt.state.edit.range(), (9, 9), "on the last e, not the line's end");
    press(&mut rt, Key::Text("u".into()));
    assert_eq!(rt.state.edit.text, text);
}

#[test]
fn in_vim_ctrl_j_and_ctrl_k_cycle_and_j_k_stay_vims() {
    let (mut rt, _sent) = vim_spelled(SPELT, 5);
    ctrl(&mut rt, 'j');
    assert_eq!(active(&rt).as_deref(), Some("use:1"));
    ctrl(&mut rt, 'k');
    ctrl(&mut rt, 'k');
    assert_eq!(active(&rt).as_deref(), Some("add"), "wraps to Add word");
    assert_eq!(rt.state.edit.text, SPELT);
    press(&mut rt, Key::Text("j".into()));
    assert_eq!(rubric_app::position::line_char(&rt.state.edit.text, rt.state.edit.focus).0, 1, "j is Vim's");

    let (mut rt, _sent) = vim_spelled(SPELT, 5);
    press(&mut rt, Key::Text("i".into()));
    rt.update(|s, _| rubric_app::inline::changed(s));
    ctrl(&mut rt, 'j');
    assert_eq!(active(&rt).as_deref(), Some("use:1"));
    ctrl(&mut rt, 'k');
    press(&mut rt, Key::Enter);
    assert_eq!(rt.state.edit.text, "We receive it.\nMore here.\n");
    assert_eq!(rt.state.vim.mode, rubric_app::vim::Mode::Insert);
}

#[test]
fn in_vim_insert_enter_takes_the_suggestion_and_esc_leaves_insert() {
    let (mut rt, _sent) = vim_spelled(SPELT, 5);
    press(&mut rt, Key::Text("i".into()));
    assert_eq!(rt.state.vim.mode, rubric_app::vim::Mode::Insert);
    rt.update(|s, _| rubric_app::inline::changed(s));
    assert_eq!(top(&rt).as_deref(), Some("spell"));
    press(&mut rt, Key::Escape);
    assert_eq!(rt.state.vim.mode, rubric_app::vim::Mode::Normal, "Esc is Vim's in Insert");

    let (mut rt, _sent) = vim_spelled(SPELT, 5);
    press(&mut rt, Key::Text("i".into()));
    rt.update(|s, _| rubric_app::inline::changed(s));
    press(&mut rt, Key::Enter);
    assert_eq!(rt.state.edit.text, "We receive it.\nMore here.\n");
    press(&mut rt, Key::Escape);
    press(&mut rt, Key::Text("u".into()));
    assert_eq!(rt.state.edit.text, SPELT, "one undo");
}

#[test]
fn with_the_spelling_tip_up_and_down_move_the_caret() {
    let (mut rt, _sent) = spelled(SPELT, 5);
    press(&mut rt, Key::Down);
    rt.update(|s, _| {
        rubric_app::state::moved(s);
    });
    assert_eq!(rubric_app::position::line_char(&rt.state.edit.text, rt.state.edit.focus).0, 1);
    assert!(rt.state.panels.is_empty());
    assert_eq!(rt.state.edit.text, SPELT);
}

#[test]
fn esc_closes_the_spelling_tip_at_that_caret() {
    let (mut rt, _sent) = spelled(SPELT, 5);
    press(&mut rt, Key::Escape);
    assert!(rt.state.panels.is_empty());
    rt.update(|s, _| rubric_app::inline::changed(s));
    assert!(rt.state.panels.is_empty(), "stays closed at the same caret");
    caret_to(&mut rt, 6);
    assert_eq!(top(&rt).as_deref(), Some("spell"));
}

#[test]
fn tab_off_prose_still_opens_the_lines_menu() {
    let text = "We recieve it.\n::: quote cite=Grandmaa\nWords.\n:::\n\nEnd.";
    let (mut rt, sent) = spelled(text, 0);
    assert_eq!(underlined(&rt), ["recieve"], "the part's line is not checked");
    caret_to(&mut rt, "We recieve it.\n::: q".len());
    assert!(rt.state.panels.is_empty());
    while sent.try_recv().is_ok() {}
    press(&mut rt, Key::Tab);
    assert_eq!(rt.state.edit.text, text);
    assert_eq!(sent_of(&sent, "rubric/part").len(), 1, "the part's menu is asked for");

    let (mut rt, _sent) = spelled(text, text.len() - "\nEnd.".len());
    press(&mut rt, Key::Tab);
    assert_eq!(top(&rt).as_deref(), Some("insert-menu"));
}

#[test]
fn a_problems_tip_wins_over_a_miss_on_its_word() {
    let (mut rt, _sent) = spelled(SPELT, 0);
    tell(&mut rt, json!([{
        "range": { "start": { "line": 0, "character": 3 }, "end": { "line": 0, "character": 10 } },
        "severity": 2, "code": "unknown-setting", "source": "rubric", "message": "x"
    }]));
    caret_to(&mut rt, 5);
    assert_eq!(top(&rt).as_deref(), Some("problem"));
    assert_eq!(underlined(&rt), ["recieve"], "one underline, the problem's");
    assert!(rt.state.spans.iter().filter(|s| s.underline.is_some()).count() == 1);
}

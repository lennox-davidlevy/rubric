//! Against the real server with the stub resolver: `cargo test -- --ignored` (starts Bun, a site
//! process and Hugo for a temporary copy of `sites/app-slice`, and stops them).

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use rubric_app::lsp::{Client, Incoming};
use serde_json::json;

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_path_buf()
}

/// The site's own files (rubric.md, hugo.toml, pages/), nothing it generated.
fn copy_site(to: &Path) {
    let from = repo().join("sites/app-slice");
    for f in ["rubric.md", "hugo.toml"] {
        std::fs::copy(from.join(f), to.join(f)).unwrap();
    }
    std::fs::create_dir_all(to.join("pages/posts")).unwrap();
    std::fs::copy(from.join("pages/posts/long.md"), to.join("pages/posts/long.md")).unwrap();
}

/// `kill -0`, which works on Linux and macOS. The child is reaped by `Client::stop`.
fn alive(pid: u32) -> bool {
    Command::new("kill").arg("-0").arg(pid.to_string()).output().is_ok_and(|o| o.status.success())
}

fn wait_for(what: &str, mut ok: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(20);
    while !ok() {
        assert!(Instant::now() < end, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
#[ignore = "starts Bun, a site process and Hugo"]
fn the_stub_server_writes_the_page_and_offers_a_pick_with_a_pin() {
    let site = std::env::temp_dir().join(format!("rubric-app-server-{}", std::process::id()));
    std::fs::create_dir_all(&site).unwrap();
    // Stops the copy's process and removes it, also when an assertion fails.
    let _cleanup = Cleanup(site.clone());
    copy_site(&site);
    let post = site.join("pages/posts/long.md");
    let uri = rubric_app::state::file_uri(&post);
    let text = std::fs::read_to_string(&post).unwrap();

    let (tx, rx) = mpsc::channel::<Incoming>();
    let client = Client::start(&repo(), &site, true, move |m| {
        let _ = tx.send(m);
    })
    .expect("the server starts");
    let pid = client.pid().unwrap();

    // Typed: a sentence at the end, then a words line with its closer.
    let typed = format!("{text}\nA sentence typed in the app.\n\n::: a quote\n:::\n");
    client.notify("textDocument/didOpen", json!({ "textDocument": { "uri": uri, "languageId": "markdown", "version": 1, "text": text } }));
    client.notify("textDocument/didChange", json!({ "textDocument": { "uri": uri, "version": 2 }, "contentChanges": [{ "text": typed }] }));
    let written = site.join("content/posts/long.md");
    wait_for("content/posts/long.md with the sentence", || {
        std::fs::read_to_string(&written).is_ok_and(|t| t.contains("A sentence typed in the app."))
    });

    // The words line asks for a pick: the stub places a quote, with a pin that acts.
    let line = typed.lines().position(|l| l == "::: a quote").unwrap() as u32;
    let id = client.request("textDocument/inlineCompletion", json!({
        "textDocument": { "uri": uri },
        "position": { "line": line, "character": 11 },
        "context": { "triggerKind": 2 },
    }));
    let end = Instant::now() + Duration::from_secs(20);
    let result = loop {
        match rx.recv_timeout(end.saturating_duration_since(Instant::now())).expect("an answer to inlineCompletion") {
            Incoming::Response { id: got, result } if got == id => break result.unwrap(),
            _ => {}
        }
    };
    let ghost = rubric_app::ghost::parse(&result, line, 2).expect("a pick");
    let pin = ghost.active().pin.clone().expect("the pick has a pin");
    assert!(pin.acts);
    assert_eq!(pin.line, line);
    assert!(pin.text.starts_with(":::") && pin.text.contains("quote"), "{}", pin.text);

    client.stop();
    wait_for("the server's process to end", || !alive(pid));
}

#[test]
#[ignore = "starts Bun, a site process and Hugo"]
fn publish_with_the_stub_builds_the_site_into_the_folder_asked() {
    let site = std::env::temp_dir().join(format!("rubric-app-publish-{}", std::process::id()));
    std::fs::create_dir_all(&site).unwrap();
    let _cleanup = Cleanup(site.clone());
    copy_site(&site);
    let out = site.join("elsewhere");

    let (tx, rx) = mpsc::channel::<Incoming>();
    let client = Client::start(&repo(), &site, true, move |m| {
        let _ = tx.send(m);
    })
    .expect("the server starts");
    let pid = client.pid().unwrap();
    let id = client.request("rubric/publish", json!({ "out": out.display().to_string() }));
    let answer = next(&rx, "an answer to rubric/publish", |m| match m {
        Incoming::Response { id: got, result } if *got == id => Some(result.clone()),
        _ => None,
    })
    .unwrap();
    assert_eq!(answer["out"], json!(out.display().to_string()), "{answer}");
    assert!(out.join("index.html").is_file());

    client.stop();
    wait_for("the server's process to end", || !alive(pid));
}

#[test]
#[ignore = "starts Bun, a site process and Hugo"]
fn publish_to_vercel_with_the_stub_builds_apart_from_public_and_answers_an_address() {
    let site = std::env::temp_dir().join(format!("rubric-app-publish-vercel-{}", std::process::id()));
    std::fs::create_dir_all(&site).unwrap();
    let _cleanup = Cleanup(site.clone());
    copy_site(&site);
    let _ = std::fs::remove_dir_all(site.join("public"));

    let (tx, rx) = mpsc::channel::<Incoming>();
    let client = Client::start(&repo(), &site, true, move |m| {
        let _ = tx.send(m);
    })
    .expect("the server starts");
    let pid = client.pid().unwrap();
    let id = client.request("rubric/publishState", json!({}));
    let state = next(&rx, "an answer to rubric/publishState", |m| match m {
        Incoming::Response { id: got, result } if *got == id => Some(result.clone()),
        _ => None,
    })
    .unwrap();
    assert_eq!(state["vercel"]["ready"], json!(true), "{state}");
    let project = state["vercel"]["project"].as_str().expect("a project").to_string();

    let id = client.request("rubric/publish", json!({ "target": "vercel" }));
    let answer = next(&rx, "an answer to rubric/publish", |m| match m {
        Incoming::Response { id: got, result } if *got == id => Some(result.clone()),
        _ => None,
    })
    .unwrap();
    assert_eq!(answer["url"], json!(format!("https://{project}.vercel.app")), "{answer}");
    assert!(site.join(".rubric/publish/vercel/index.html").is_file());
    assert!(!site.join("public").exists(), "the folder publish's folder is untouched");

    client.stop();
    wait_for("the server's process to end", || !alive(pid));
}

/// The next message `want` picks out, within 20 s.
fn next<T>(rx: &mpsc::Receiver<Incoming>, what: &str, mut want: impl FnMut(&Incoming) -> Option<T>) -> T {
    let end = Instant::now() + Duration::from_secs(20);
    loop {
        let m = rx.recv_timeout(end.saturating_duration_since(Instant::now())).unwrap_or_else(|_| panic!("timed out waiting for {what}"));
        if let Some(t) = want(&m) {
            return t;
        }
    }
}

#[test]
#[ignore = "starts Bun, a site process and Hugo"]
fn a_new_part_is_drafted_rerolled_kept_and_cancelled_with_the_stub() {
    use rubric_app::draft::{self, Asked, View, What};

    let site = std::env::temp_dir().join(format!("rubric-app-draft-{}", std::process::id()));
    std::fs::create_dir_all(&site).unwrap();
    let _cleanup = Cleanup(site.clone());
    copy_site(&site);
    let post = site.join("pages/posts/long.md");
    let uri = rubric_app::state::file_uri(&post);
    let text = std::fs::read_to_string(&post).unwrap();

    let (tx, rx) = mpsc::channel::<Incoming>();
    let client = Client::start(&repo(), &site, true, move |m| {
        let _ = tx.send(m);
    })
    .expect("the server starts");
    let pid = client.pid().unwrap();

    let mut edit = rune::TextEdit::new(format!("{text}\n::: new: a tide clock\n:::\n\n::: new: a failing bell\n:::\n\n::: new: a brass bell\n:::\n\n::: new: a quote from the keeper\n:::\n"));
    let mut version = 1;
    client.notify("textDocument/didOpen", json!({ "textDocument": { "uri": uri, "languageId": "markdown", "version": version, "text": edit.text } }));
    let line_of = |text: &str, l: &str| text.lines().position(|x| x == l).unwrap_or_else(|| panic!("no line {l:?}")) as u32;
    let ask = |action: Option<&str>, line: u32, extra: serde_json::Value| {
        let mut p = draft::params(action, &uri, line);
        p.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        let id = client.request("rubric/draft", p);
        next(&rx, "an answer to rubric/draft", |m| match m {
            Incoming::Response { id: got, result } if *got == id => Some(result.clone().expect("no error")),
            _ => None,
        })
    };
    let drafted = |status: &str, words: &str| {
        next(&rx, "rubric/drafted", |m| match m {
            Incoming::Notification { method, params } if method == "rubric/drafted" && params["status"] == status && params["words"] == words => Some(params.clone()),
            _ => None,
        })
    };

    // The server's word for the line, before anything is drafted.
    let clock = line_of(&edit.text, "::: new: a tide clock");
    let view = View::parse(&ask(None, clock, json!({}))).expect("a view");
    assert_eq!(view.words, "a tide clock");
    // The stand-in names itself as its row shows it.
    assert_eq!(view.drafter.as_deref(), Some("Test"));
    // Each tool comes with the name the writer reads.
    let id = client.request("rubric/harnesses", json!({}));
    let tools = next(&rx, "an answer to rubric/harnesses", |m| match m {
        Incoming::Response { id: got, result } if *got == id => Some(result.clone().expect("no error")),
        _ => None,
    });
    let tools = rubric_app::draft::Tool::list(&tools);
    assert!(tools.iter().any(|t| t.name == "claude" && t.label == "Claude Code"), "{tools:?}");
    assert!(ids(&view).contains(&"build".to_string()));

    // Drafted: the page's content draws it.
    ask(Some("build"), clock, json!({}));
    let ready = drafted("ready", "a tide clock");
    let name = ready["name"].as_str().unwrap().to_string();
    let written = site.join("content/posts/long.md");
    wait_for("the draft in content/", || std::fs::read_to_string(&written).is_ok_and(|t| t.contains(&name)));
    let view = View::parse(&ask(None, clock, json!({}))).unwrap();
    assert_eq!((view.status.as_deref(), view.name.as_deref()), (Some("ready"), Some(name.as_str())));

    // Rerolled with notes: another take, named as the notes say.
    ask(Some("reroll"), clock, json!({ "change": "name it tide-two" }));
    assert_eq!(drafted("ready", "a tide clock")["name"], "tide-two");

    // Two takes: the first back on screen, then the second again.
    let view = View::parse(&ask(None, clock, json!({}))).unwrap();
    assert_eq!((view.take, view.takes, view.list.len()), (Some(2), 2, 2));
    assert!(ids(&view).contains(&"takes".to_string()));
    let first = View::parse(&ask(Some("take"), clock, json!({ "to": 1 }))).unwrap();
    assert_eq!((first.take, first.name.as_deref()), (Some(1), Some(name.as_str())));
    assert_eq!(View::parse(&ask(Some("take"), clock, json!({ "to": 2 }))).unwrap().take, Some(2));

    // Kept for the site: the line is the part's, and the site has the part.
    let asked = Asked { line: clock, text: "::: new: a tide clock".into(), what: What::Act };
    let kept = ask(Some("keep"), clock, json!({ "global": false }));
    assert!(draft::replace(&mut edit, &asked, &kept), "{kept}");
    assert!(edit.text.lines().nth(clock as usize).unwrap().contains("tide-two"), "{}", edit.text);
    assert!(!edit.text.contains("new: a tide clock"));
    assert_eq!(kept["part"]["name"], "tide-two");
    assert!(site.join("parts/tide-two/part.yaml").is_file());
    version += 1;
    client.notify("textDocument/didChange", json!({ "textDocument": { "uri": uri, "version": version }, "contentChanges": [{ "text": edit.text }] }));

    // A draft that fails: the line's menu offers another try.
    let bell = line_of(&edit.text, "::: new: a failing bell");
    ask(Some("build"), bell, json!({}));
    drafted("failed", "a failing bell");
    let view = View::parse(&ask(None, bell, json!({}))).unwrap();
    assert_eq!(view.status.as_deref(), Some("failed"));
    assert_eq!(ids(&view)[0], "retry");

    // A draft cancelled: the line keeps its words, without `new:`.
    let brass = line_of(&edit.text, "::: new: a brass bell");
    ask(Some("build"), brass, json!({}));
    drafted("ready", "a brass bell");
    let asked = Asked { line: brass, text: "::: new: a brass bell".into(), what: What::Act };
    assert!(draft::replace(&mut edit, &asked, &ask(Some("cancel"), brass, json!({}))));
    assert_eq!(edit.text.lines().nth(brass as usize), Some("::: a brass bell"));

    // Words near a part the site has: the menu lists it, and using it puts it on the line.
    let keeper = line_of(&edit.text, "::: new: a quote from the keeper");
    let view = View::parse(&ask(None, keeper, json!({}))).unwrap();
    assert!(view.near.iter().any(|n| n.name == "quote"), "{:?}", view.near);
    assert!(ids(&view).contains(&"near".to_string()));
    client.notify("rubric/peek", json!({ "uri": uri, "line": keeper, "part": "quote" }));
    let asked = Asked { line: keeper, text: "::: new: a quote from the keeper".into(), what: What::Act };
    assert!(draft::replace(&mut edit, &asked, &ask(Some("use"), keeper, json!({ "part": "quote" }))));
    assert_eq!(edit.text.lines().nth(keeper as usize), Some("::: quote"));

    // The tracked site gained nothing.
    assert!(!repo().join("sites/app-slice/parts").exists());

    client.stop();
    wait_for("the server's process to end", || !alive(pid));
}

#[test]
#[ignore = "starts Bun, a site process and Hugo"]
fn a_part_is_inserted_changed_into_a_variant_kept_rerolled_and_removed_with_the_stub() {
    use rubric_app::draft::{self, Asked, View, What};
    use rubric_app::part::{self, Part};

    let site = std::env::temp_dir().join(format!("rubric-app-part-{}", std::process::id()));
    std::fs::create_dir_all(&site).unwrap();
    let _cleanup = Cleanup(site.clone());
    copy_site(&site);
    let post = site.join("pages/posts/long.md");
    let uri = rubric_app::state::file_uri(&post);
    let text = std::fs::read_to_string(&post).unwrap();

    let (tx, rx) = mpsc::channel::<Incoming>();
    let client = Client::start(&repo(), &site, true, move |m| {
        let _ = tx.send(m);
    })
    .expect("the server starts");
    let pid = client.pid().unwrap();

    let mut edit = rune::TextEdit::new(format!("{text}\n\n::: new: a tide clock\n:::\n"));
    let mut version = 1;
    client.notify("textDocument/didOpen", json!({ "textDocument": { "uri": uri, "languageId": "markdown", "version": version, "text": edit.text } }));
    let mut sync = |edit: &rune::TextEdit| {
        version += 1;
        client.notify("textDocument/didChange", json!({ "textDocument": { "uri": uri, "version": version }, "contentChanges": [{ "text": edit.text }] }));
    };
    let line_of = |text: &str, l: &str| text.lines().position(|x| x == l).unwrap_or_else(|| panic!("no line {l:?} in {text}")) as u32;
    let call = |method: &str, p: serde_json::Value| {
        let id = client.request(method, p);
        next(&rx, method, |m| match m {
            Incoming::Response { id: got, result } if *got == id => Some(result.clone().expect("no error")),
            _ => None,
        })
    };
    let ask = |action: Option<&str>, line: u32, extra: serde_json::Value| {
        let mut p = draft::params(action, &uri, line);
        p.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        call("rubric/draft", p)
    };
    let ready = |name: &dyn Fn(&str) -> bool| {
        next(&rx, "rubric/drafted", |m| match m {
            Incoming::Notification { method, params } if method == "rubric/drafted" && params["status"] == "ready" && params["name"].as_str().is_some_and(name) => Some(params.clone()),
            _ => None,
        })
    };
    let written = site.join("content/posts/long.md");

    // Inserted on the empty line: the page draws a quote there.
    let empty = line_of(&edit.text, "");
    let entry = rubric_app::insert::Entry { name: "quote".into(), ..Default::default() };
    rubric_app::insert::place(&mut edit, empty, &entry);
    let body = rubric_app::position::line_range(&edit.text, empty + 1).start;
    edit.set_caret(body);
    edit.insert("Water before food.\n");
    sync(&edit);
    wait_for("the quote in content/", || std::fs::read_to_string(&written).is_ok_and(|t| t.contains("{{< quote")));
    let quote = line_of(&edit.text, "::: quote");
    let p = Part::parse(&call("rubric/part", json!({ "uri": uri, "line": quote }))).expect("a part");
    assert_eq!((p.name.as_str(), p.kind.as_str(), p.close), ("quote", "catalog", Some(quote + 2)));

    // Change…: the words after the colon, and a variant drafted from them.
    let lead = edit.text.lines().nth(quote as usize).unwrap().to_string();
    part::set_line(&mut edit, quote, &format!("{} : torn edge", part::lead(&lead)));
    sync(&edit);
    let view = View::parse(&ask(None, quote, json!({}))).expect("a view");
    assert_eq!(view.of.as_deref(), Some("quote"));
    ask(Some("build"), quote, json!({ "variant": true }));
    let name = ready(&|n| n.starts_with("quote--"))["name"].as_str().unwrap().to_string();
    let view = View::parse(&ask(None, quote, json!({}))).unwrap();
    assert_eq!((view.status.as_deref(), view.new_variant.as_deref()), (Some("ready"), Some("quote")));

    // Kept: the line asks for the variant, and the server reads it so.
    let asked = Asked { line: quote, text: edit.text.lines().nth(quote as usize).unwrap().to_string(), what: What::Act };
    assert!(draft::replace(&mut edit, &asked, &ask(Some("keep"), quote, json!({ "global": false }))));
    let kept = edit.text.lines().nth(quote as usize).unwrap().to_string();
    assert_eq!(kept, format!("::: quote variant={}", &name["quote--".len()..]));
    assert!(site.join("parts").join(&name).join("part.yaml").is_file());
    sync(&edit);
    let p = Part::parse(&call("rubric/part", json!({ "uri": uri, "line": quote }))).unwrap();
    assert_eq!(p.kind, "variant");

    // Back to quote.
    let asked = Asked { line: quote, text: kept, what: What::Act };
    assert!(draft::replace(&mut edit, &asked, &ask(Some("plain"), quote, json!({}))));
    assert_eq!(edit.text.lines().nth(quote as usize), Some("::: quote"));
    sync(&edit);

    // A new part kept for the site, rerolled on its own line, then removed from the site.
    let clock = line_of(&edit.text, "::: new: a tide clock");
    ask(Some("build"), clock, json!({}));
    let clock_name = ready(&|n| !n.starts_with("quote"))["name"].as_str().unwrap().to_string();
    let asked = Asked { line: clock, text: "::: new: a tide clock".into(), what: What::Act };
    assert!(draft::replace(&mut edit, &asked, &ask(Some("keep"), clock, json!({ "global": false }))));
    sync(&edit);
    let own = site.join("parts").join(&clock_name);
    assert!(own.join("part.yaml").is_file());
    let p = Part::parse(&call("rubric/part", json!({ "uri": uri, "line": clock }))).unwrap();
    assert_eq!(p.kind, "own");
    ask(Some("reroll"), clock, json!({ "change": "" }));
    ready(&|n| n == clock_name);
    let view = View::parse(&ask(None, clock, json!({}))).unwrap();
    assert_eq!((view.status.as_deref(), view.takes), (Some("ready"), 2));
    ask(Some("keep"), clock, json!({ "global": false }));
    let removed = ask(Some("remove"), clock, json!({}));
    assert!(removed.get("removed").is_some(), "{removed}");
    assert!(!own.exists(), "the site's parts/ lost it");

    client.stop();
    wait_for("the server's process to end", || !alive(pid));
}

#[test]
#[ignore = "starts Bun, a site process and Hugo"]
fn the_app_started_on_a_site_folder_opens_its_newest_post() {
    let site = std::env::temp_dir().join(format!("rubric-app-folder-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&site);
    std::fs::create_dir_all(&site).unwrap();
    let _cleanup = Cleanup(site.clone());
    copy_site(&site);
    let from = repo().join("sites/app-slice");
    std::fs::copy(from.join("pages/_index.md"), site.join("pages/_index.md")).unwrap();
    let older = site.join("pages/posts/older.md");
    let newest = site.join("pages/posts/newest.md");
    std::fs::write(&older, "---\ntitle: Older walk\ndate: 2026-10-01\n---\n\nOld.\n").unwrap();
    std::fs::write(&newest, "---\ntitle: Newest coast walk\ndate: 2026-11-24\n---\n\nFresh.\n").unwrap();

    let (tx, rx) = mpsc::channel::<Incoming>();
    let client = Client::start(&repo(), &site, true, move |m| {
        let _ = tx.send(m);
    })
    .expect("the server starts");
    let pid = client.pid().unwrap();

    let mut state = rubric_app::state::State::open_folder(site.clone());
    rubric_app::state::connected(&mut state, client);
    let req_id = state.pages_req.expect("connected asked rubric/pages");

    let answer = next(&rx, "rubric/pages response", |m| match m {
        Incoming::Response { id, .. } if *id == req_id => Some(m.clone()),
        _ => None,
    });
    assert!(rubric_app::state::incoming(&mut state, answer));
    assert_eq!(state.path, newest);
    assert_eq!(state.title, "Newest coast walk");
    assert_eq!(state.edit.text, "Fresh.\n");
    assert_eq!(rubric_app::state::full_text(&state), "---\ntitle: Newest coast walk\ndate: 2026-11-24\n---\n\nFresh.\n");
    assert!(!state.waiting_for_page);

    // Server also notifies rubric/page for the newly opened post.
    let newest_uri = rubric_app::state::file_uri(&newest);
    let page_url = next(&rx, "rubric/page for newest post", |m| match m {
        Incoming::Notification { method, params }
            if method == "rubric/page"
                && params["uri"].as_str().map(rubric_app::state::unescaped) == Some(rubric_app::state::unescaped(&newest_uri)) =>
        {
            params["url"].as_str().map(str::to_string)
        }
        _ => None,
    });
    assert!(page_url.contains("/posts/newest"), "unexpected page url: {page_url}");

    rubric_app::state::shut(&mut state);
    wait_for("the server's process to end", || !alive(pid));
}

/// Reads the initial SSE burst from the site's cursor relay (`/events`) and returns the last
/// cursor event's `url` field, if present.
fn relay_cursor_url(site: &Path) -> Option<String> {
    use std::io::{Read, Write};
    let serve: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(site.join(".rubric/serve.json")).ok()?).ok()?;
    let port = serve["relay"].as_u64()? as u16;
    let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).ok()?;
    stream.set_read_timeout(Some(Duration::from_millis(250))).ok()?;
    stream.write_all(b"GET /events HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n").ok()?;
    let mut buf = [0u8; 4096];
    let n = stream.read(&mut buf).ok()?;
    let body = String::from_utf8_lossy(&buf[..n]);
    body.lines()
        .filter_map(|l| l.strip_prefix("data: "))
        .filter_map(|d| serde_json::from_str::<serde_json::Value>(d).ok())
        .filter_map(|v| v.get("url").and_then(|u| u.as_str()).map(str::to_string))
        .last()
}

#[test]
#[ignore = "starts Bun, a site process and Hugo"]
fn switching_between_two_posts_moves_the_relays_page_address_to_the_second() {
    let site = std::env::temp_dir().join(format!("rubric-app-switch-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&site);
    std::fs::create_dir_all(&site).unwrap();
    let _cleanup = Cleanup(site.clone());
    copy_site(&site);
    let from = repo().join("sites/app-slice");
    std::fs::copy(from.join("pages/_index.md"), site.join("pages/_index.md")).unwrap();
    let first = site.join("pages/posts/first-post.md");
    let second = site.join("pages/posts/second-post.md");
    std::fs::write(&first, "---\ntitle: First post\ndate: 2026-11-20\n---\n\nFirst body.\n").unwrap();
    std::fs::write(&second, "---\ntitle: Second post\ndate: 2026-11-19\n---\n\nSecond body.\n").unwrap();

    let (tx, rx) = mpsc::channel::<Incoming>();
    let client = Client::start(&repo(), &site, true, move |m| {
        let _ = tx.send(m);
    })
    .expect("the server starts");
    let pid = client.pid().unwrap();

    // Open the first post and wait for its page address on the relay.
    let mut state = rubric_app::state::State::open(first.clone(), std::fs::read_to_string(&first).unwrap());
    rubric_app::state::connected(&mut state, client);
    let first_uri = rubric_app::state::file_uri(&first);
    let first_url = next(&rx, "rubric/page for first post", |m| match m {
        Incoming::Notification { method, params }
            if method == "rubric/page"
                && params["uri"].as_str().map(rubric_app::state::unescaped) == Some(rubric_app::state::unescaped(&first_uri)) =>
        {
            params["url"].as_str().map(str::to_string)
        }
        _ => None,
    });
    assert!(first_url.contains("/posts/first-post"), "unexpected first url: {first_url}");
    wait_for("relay cursor on first post", || {
        relay_cursor_url(&site).is_some_and(|u| u.contains("/posts/first-post"))
    });

    // Switch to the second post through the app's switch path (didClose + open_document + didOpen + rubric/cursor).
    let mut rt = rune::Runtime::with_text(state, rubric_app::view, (1000.0, 700.0), rune::Env::new(false, 1.0), rubric_app::fonts::text_system());
    let second_clone = second.clone();
    rt.update(move |s, tx| {
        assert!(rubric_app::state::switch_document(s, second_clone, tx));
    });
    assert_eq!(rt.state.path, second);
    assert_eq!(rt.state.version, 1);

    let second_uri = rubric_app::state::file_uri(&second);
    let second_url = next(&rx, "rubric/page for second post", |m| match m {
        Incoming::Notification { method, params }
            if method == "rubric/page"
                && params["uri"].as_str().map(rubric_app::state::unescaped) == Some(rubric_app::state::unescaped(&second_uri)) =>
        {
            params["url"].as_str().map(str::to_string)
        }
        _ => None,
    });
    assert!(second_url.contains("/posts/second-post"), "unexpected second url: {second_url}");
    wait_for("relay cursor on second post", || {
        relay_cursor_url(&site).is_some_and(|u| u.contains("/posts/second-post"))
    });

    rubric_app::state::shut(&mut rt.state);
    wait_for("the server's process to end", || !alive(pid));
}

#[test]
#[ignore = "starts Bun, a site process and Hugo"]
fn a_pick_on_a_post_with_six_lines_of_front_matter_places_its_part_on_that_line() {
    let site = std::env::temp_dir().join(format!("rubric-app-fm-pick-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&site);
    std::fs::create_dir_all(&site).unwrap();
    let _cleanup = Cleanup(site.clone());
    copy_site(&site);

    // Exactly 6 lines of front matter (lines 0..=5), blank line 6, then body starting at file line 7.
    let post = site.join("pages/posts/coast.md");
    let raw = "---\ntitle: \"Three days on the coast path\"\ndate: 2026-06-12\ndraft: false\ntags: [coast, walking]\n---\n\nFirst paragraph.\n\n::: a quote\nWords inside the quote.\n:::\n";
    std::fs::write(&post, raw).unwrap();

    let (tx, rx) = mpsc::channel::<Incoming>();
    let client = Client::start(&repo(), &site, true, move |m| {
        let _ = tx.send(m);
    })
    .expect("the server starts");
    let pid = client.pid().unwrap();

    let mut s = rubric_app::state::State::open(post.clone(), raw.into());
    assert_eq!(rubric_app::state::line_shift(&s), 7);
    let quote_end = rubric_app::position::line_range(&s.edit.text, 2).end;
    s.edit.set_caret(quote_end);
    rubric_app::state::connected(&mut s, client);
    let asked_id = s.asked.expect("connected asks inlineCompletion for body line 2").0;

    let result = next(&rx, "inlineCompletion response", |m| match m {
        Incoming::Response { id, result } if *id == asked_id => Some(result.clone()),
        _ => None,
    });
    assert!(rubric_app::state::incoming(&mut s, Incoming::Response { id: asked_id, result }));
    let ghost = rubric_app::state::showing(&s).expect("pick showing on body line 2");
    assert_eq!(ghost.line, 2);
    assert_eq!(ghost.active().pin.as_ref().unwrap().line, 2);

    // Take the pick with Tab via Runtime so the full app path runs and notifies the server.
    s.width = 1000.0;
    s.height = 700.0;
    let mut rt = rune::Runtime::with_text(s, rubric_app::view, (1000.0, 700.0), rune::Env::new(false, 1.0), rubric_app::fonts::text_system());
    rt.on_key = Some(rubric_app::editor::window_key);
    rt.frame(0.0);
    rt.key(rune::KeyEvent { key: rune::Key::Tab, mods: rune::Mods::default() });
    rt.frame(1.0 / 60.0);

    assert_eq!(rt.state.edit.text.lines().nth(2), Some("::: quote"));
    let written = site.join("content/posts/coast.md");
    wait_for("content/posts/coast.md draws quote shortcode", || {
        std::fs::read_to_string(&written).is_ok_and(|t| t.contains("{{< quote") && t.contains("Words inside the quote."))
    });

    rubric_app::state::shut(&mut rt.state);
    wait_for("the server's process to end", || !alive(pid));
}

#[test]
#[ignore = "starts Bun, a site process and Hugo"]
fn a_new_post_is_in_rubric_pages_and_after_delete_is_gone() {
    let site = std::env::temp_dir().join(format!("rubric-app-s5-new-del-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&site);
    std::fs::create_dir_all(&site).unwrap();
    let _cleanup = Cleanup(site.clone());
    copy_site(&site);
    let from = repo().join("sites/app-slice");
    std::fs::copy(from.join("pages/_index.md"), site.join("pages/_index.md")).unwrap();
    let long = site.join("pages/posts/long.md");

    let (tx, rx) = mpsc::channel::<Incoming>();
    let client = Client::start(&repo(), &site, true, move |m| {
        let _ = tx.send(m);
    })
    .expect("the server starts");
    let pid = client.pid().unwrap();

    let mut s = rubric_app::state::State::open(long.clone(), std::fs::read_to_string(&long).unwrap());
    s.width = 1000.0;
    s.height = 700.0;
    rubric_app::state::connected(&mut s, client);
    let mut rt = rune::Runtime::with_text(s, rubric_app::view, (1000.0, 700.0), rune::Env::new(false, 1.0), rubric_app::fonts::text_system());
    rt.on_key = Some(rubric_app::editor::window_key);
    rt.frame(0.0);

    // Create a new post via the app's New post path.
    rt.update(|s, tx| {
        assert!(rubric_app::posts::new_post(s, tx));
    });
    let untitled = site.join("pages/posts/untitled.md");
    assert_eq!(rt.state.path, untitled);
    let req_id = rt.state.pages_req.expect("new_post asks rubric/pages");
    let res = next(&rx, "rubric/pages after New post", |m| match m {
        Incoming::Response { id, .. } if *id == req_id => Some(m.clone()),
        _ => None,
    });
    assert!(rubric_app::state::incoming(&mut rt.state, res));
    let pages = rt.state.site_pages.as_ref().expect("site_pages populated");
    let untitled_uri = rubric_app::state::file_uri(&untitled);
    let entry = pages.pages.iter()
        .find(|p| rubric_app::state::unescaped(&p.uri) == rubric_app::state::unescaped(&untitled_uri))
        .expect("new post listed in rubric/pages");
    assert_eq!(entry.title, "Untitled");
    assert!(entry.draft);
    let content_untitled = site.join("content/posts/untitled.md");
    wait_for("content/posts/untitled.md drawn", || content_untitled.is_file());

    // Delete the new post: moves to .rubric/trash/, removes content/, and drops from rubric/pages.
    let untitled_clone = untitled.clone();
    rt.update(move |s, tx| {
        assert!(rubric_app::posts::delete_post(s, untitled_clone, tx));
    });
    assert!(!untitled.exists());
    assert!(site.join(".rubric/trash/untitled.md").is_file());
    assert_eq!(rt.state.path, long, "reverted to the remaining post");

    let req_id2 = rt.state.pages_req.expect("delete_post asks rubric/pages");
    let res2 = next(&rx, "rubric/pages after Delete", |m| match m {
        Incoming::Response { id, .. } if *id == req_id2 => Some(m.clone()),
        _ => None,
    });
    assert!(rubric_app::state::incoming(&mut rt.state, res2));
    let pages2 = rt.state.site_pages.as_ref().unwrap();
    assert!(
        !pages2.pages.iter().any(|p| rubric_app::state::unescaped(&p.uri) == rubric_app::state::unescaped(&untitled_uri)),
        "deleted post gone from rubric/pages"
    );
    wait_for("content/posts/untitled.md removed", || !content_untitled.exists());

    rubric_app::state::shut(&mut rt.state);
    wait_for("the server's process to end", || !alive(pid));
}

#[test]
#[ignore = "starts Bun, a site process and Hugo"]
fn a_new_site_opens_its_first_post_joins_sites_list_and_switching_stops_old_site_process_and_its_hugo() {
    let root = std::env::temp_dir().join(format!("rubric-app-s6-sites-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let cfg = root.join("config");
    let site1 = root.join("harbor-log");
    let site2 = root.join("second-site");
    std::fs::create_dir_all(&cfg).unwrap();
    std::fs::create_dir_all(&site2).unwrap();
    let _c1 = Cleanup(site1.clone());
    let _c2 = Cleanup(site2.clone());
    copy_site(&site2);
    let from = repo().join("sites/app-slice");
    std::fs::copy(from.join("pages/_index.md"), site2.join("pages/_index.md")).unwrap();

    // 1. Make a new site with `run_new_site` (`rubric new`), start its server, open its first page,
    //    and confirm it is persisted in `sites.json`.
    let created = rubric_app::sites::run_new_site(&repo(), &site1, "Harbor Log").expect("rubric new succeeds");
    assert!(created.join("rubric.md").is_file());
    assert_eq!(rubric_app::sites::read_site_name(&created), "Harbor Log");

    let (tx1, rx1) = mpsc::channel::<Incoming>();
    let client1 = Client::start(&repo(), &created, true, move |m| {
        let _ = tx1.send(m);
    })
    .expect("first site server starts");
    let bridge1_pid = client1.pid().unwrap();

    let mut s = rubric_app::state::State::open_folder(created.clone());
    s.sites.config_dir = Some(cfg.clone());
    rubric_app::sites::remember_site(&mut s, &created);
    rubric_app::state::connected(&mut s, client1);
    let req_id = s.pages_req.expect("connected asks rubric/pages");
    let answer = next(&rx1, "rubric/pages for new site", |m| match m {
        Incoming::Response { id, .. } if *id == req_id => Some(m.clone()),
        _ => None,
    });
    assert!(rubric_app::state::incoming(&mut s, answer));
    assert!(!s.waiting_for_page, "opened first post or home page of new site");
    assert!(s.path.is_file(), "opened file exists: {}", s.path.display());

    // Confirm the new site joined `sites.json`.
    let saved = rubric_app::sites::load_list(Some(&cfg));
    assert_eq!(saved.len(), 1);
    assert_eq!(saved[0].name, "Harbor Log");

    // Read the running site-process PID (and wait until `.rubric/serve.json` is written).
    let serve1 = created.join(".rubric/serve.json");
    wait_for("site1 serve.json", || serve1.is_file());
    let serve1_json: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&serve1).unwrap()).unwrap();
    let site1_pid = serve1_json["pid"].as_u64().expect("site1 pid in serve.json") as u32;
    assert!(alive(site1_pid), "site1 process is running before switch");

    // 2. Switch to site2 through the app's switch path: the old client says `rubric/leave` and
    //    stops, and with no other editor on site1, its process and Hugo stop.
    let hugo1_pid = hugo_pid(&created).expect("site1's Hugo is running");
    let mut rt = rune::Runtime::with_text(s, rubric_app::view, (1000.0, 700.0), rune::Env::new(false, 1.0), rubric_app::fonts::text_system());
    let site2_clone = site2.clone();
    rt.state.on_switch_site = Some(Box::new(|_, _, _| {}));
    let t0 = Instant::now();
    rt.update(move |s, tx| {
        assert!(rubric_app::sites::switch_to_site(s, site2_clone, tx));
    });

    // Within one second of the switch, no process of site1 is still running.
    let deadline = t0 + Duration::from_secs(1);
    while (alive(site1_pid) || alive(bridge1_pid) || alive(hugo1_pid)) && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(25));
    }
    assert!(!alive(site1_pid), "site1 server process must stop within 1 s after switching");
    assert!(!alive(bridge1_pid), "site1 bridge process must stop within 1 s after switching");
    assert!(!alive(hugo1_pid), "site1's Hugo must stop within 1 s after switching");
    eprintln!("site1 stopped {:?} after the switch", t0.elapsed());

    // Start site2's client and verify it connects and opens its post.
    let (tx2, rx2) = mpsc::channel::<Incoming>();
    let client2 = Client::start(&repo(), &site2, true, move |m| {
        let _ = tx2.send(m);
    })
    .expect("second site server starts");
    let bridge2_pid = client2.pid().unwrap();
    rubric_app::state::connected(&mut rt.state, client2);
    let req2 = rt.state.pages_req.expect("connected on site2 asks rubric/pages");
    let ans2 = next(&rx2, "rubric/pages for site2", |m| match m {
        Incoming::Response { id, .. } if *id == req2 => Some(m.clone()),
        _ => None,
    });
    assert!(rubric_app::state::incoming(&mut rt.state, ans2));
    assert!(rt.state.path.starts_with(std::fs::canonicalize(&site2).unwrap()));
    let serve2 = site2.join(".rubric/serve.json");
    wait_for("site2 serve.json", || serve2.is_file());
    let serve2_json: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&serve2).unwrap()).unwrap();
    let site2_pid = serve2_json["pid"].as_u64().expect("site2 pid in serve.json") as u32;

    rubric_app::state::shut(&mut rt.state);
    wait_for("site2 bridge to end", || !alive(bridge2_pid));
    // The second site's process is stopped too, before its folder goes, and checked gone.
    let _ = Command::new("bun").arg(repo().join("src/cli.ts")).arg("stop").arg(&site2).current_dir(repo()).output();
    wait_for("site2 process to end", || !alive(site2_pid));
    let _ = std::fs::remove_dir_all(&root);
}

/// The pid of the Hugo serving `site`, found by the port in its `serve.json`.
fn hugo_pid(site: &Path) -> Option<u32> {
    let serve: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(site.join(".rubric/serve.json")).ok()?).ok()?;
    let port = serve["port"].as_u64()?;
    let out = Command::new("pgrep").arg("-f").arg("--").arg(format!("--renderToMemory --port {port} ")).output().ok()?;
    String::from_utf8_lossy(&out.stdout).lines().next()?.trim().parse().ok()
}

#[test]
#[ignore = "starts Bun, a site process and Hugo"]
fn a_client_that_arrives_for_a_site_already_left_says_leave_and_that_sites_process_stops() {
    let root = std::env::temp_dir().join(format!("rubric-app-s9-abc-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let site_b = root.join("b");
    let site_c = root.join("c");
    for d in [&site_b, &site_c] {
        std::fs::create_dir_all(d).unwrap();
        copy_site(d);
    }
    let _cb = Cleanup(site_b.clone());
    let _cc = Cleanup(site_c.clone());

    // The app went A -> B -> C before B's server answered: B's client arrives late.
    let mut s = rubric_app::state::State::open_folder(site_c.clone());
    s.site_gen = 2;
    let client_b = Client::start(&repo(), &site_b, true, |_| {}).expect("B's server starts");
    let bridge_b = client_b.pid().unwrap();
    let serve_b = site_b.join(".rubric/serve.json");
    wait_for("B's serve.json", || serve_b.is_file());
    let pid_b = serde_json::from_str::<serde_json::Value>(&std::fs::read_to_string(&serve_b).unwrap()).unwrap()["pid"].as_u64().unwrap() as u32;
    wait_for("B's Hugo", || hugo_pid(&site_b).is_some());
    let hugo_b = hugo_pid(&site_b).unwrap();

    let t0 = Instant::now();
    rubric_app::state::client_arrived(&mut s, client_b, &site_b, 1);
    assert!(s.client.is_none(), "a late client never becomes the app's");
    let deadline = t0 + Duration::from_secs(1);
    while (alive(pid_b) || alive(hugo_b) || alive(bridge_b)) && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(25));
    }
    assert!(!alive(pid_b) && !alive(hugo_b) && !alive(bridge_b), "no process of B is left");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
#[ignore = "starts Bun, a site process and real Hugo"]
fn a_cover_image_added_while_hugo_runs_is_served_and_drawn_on_the_page() {
    let site = std::env::temp_dir().join(format!("rubric-app-s9-cover-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&site);
    let created = rubric_app::sites::run_new_site(&repo(), &site, "Cover Test").expect("rubric new succeeds");
    let _cleanup = Cleanup(created.clone());
    let (tx, rx) = mpsc::channel::<Incoming>();
    let client = Client::start(&repo(), &created, true, move |m| {
        let _ = tx.send(m);
    })
    .expect("the server starts");
    let url = next(&rx, "rubric/serving with a url", |m| match m {
        Incoming::Notification { method, params } if method == "rubric/serving" => params["url"].as_str().map(str::to_string),
        _ => None,
    });
    let port: u16 = url.trim_end_matches('/').rsplit(':').next().unwrap().parse().unwrap();
    assert!(created.join("static").is_dir());
    let post = std::fs::read_dir(created.join("pages/posts")).unwrap().flatten().map(|e| e.path()).find(|p| p.extension().is_some_and(|e| e == "md")).expect("a first post");
    let slug = post.file_stem().unwrap().to_string_lossy().into_owned();
    wait_for("the first post served", || http_get(port, &format!("/posts/{slug}/")).is_some_and(|(code, _)| code == 200));

    std::fs::create_dir_all(created.join("static/images")).unwrap();
    std::fs::write(created.join("static/images/coast.png"), [0x89, 0x50, 0x4e, 0x47]).unwrap();
    let uri = rubric_app::state::file_uri(&post);
    client.notify("textDocument/didOpen", json!({ "textDocument": {
        "uri": uri, "languageId": "markdown", "version": 1,
        "text": "---\ntitle: \"The first post\"\ndate: 2026-11-27\ncover: /images/coast.png\n---\n\nBody.\n",
    }}));
    wait_for("the cover image served", || http_get(port, "/images/coast.png").is_some_and(|(code, _)| code == 200));
    wait_for("the cover drawn on the page", || http_get(port, &format!("/posts/{slug}/")).is_some_and(|(_, body)| body.contains("part-cover") && body.contains("/images/coast.png")));
    client.stop();
}

/// A plain GET against Hugo on `port`: the status code and the body.
fn http_get(port: u16, path: &str) -> Option<(u16, String)> {
    use std::io::{Read, Write};
    let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).ok()?;
    stream.set_read_timeout(Some(Duration::from_secs(2))).ok()?;
    stream.write_all(format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n").as_bytes()).ok()?;
    let mut buf = Vec::new();
    stream.read_to_end(&mut buf).ok()?;
    let text = String::from_utf8_lossy(&buf).into_owned();
    let code = text.split_whitespace().nth(1)?.parse().ok()?;
    Some((code, text))
}

/// The ids of the rows of a line's menu.
fn ids(view: &rubric_app::draft::View) -> Vec<String> {
    rubric_app::draft::menu_rows(view, None).0.iter().filter(|r| r.takes_focus()).filter_map(|r| r.id().map(str::to_string)).collect()
}

/// The servers these tests start keep themes on the shared shelf
/// (`$XDG_CONFIG_HOME/rubric/themes`): a config folder of the run's own, never the writer's.
/// Set once, before the first server that could keep one starts.
fn isolated_config() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        // An earlier run's, its process gone, is swept: a run has no end to remove its own at.
        for e in std::fs::read_dir(std::env::temp_dir()).into_iter().flatten().flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if let Some(pid) = name.strip_prefix("rubric-app-config-").and_then(|p| p.parse::<u32>().ok())
                && pid != std::process::id()
                && !alive(pid)
            {
                let _ = std::fs::remove_dir_all(e.path());
            }
        }
        let dir = std::env::temp_dir().join(format!("rubric-app-config-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // SAFETY: std's own environment lock covers its reads and the servers' spawns; these
        // tests read no environment through libc while it is set.
        unsafe { std::env::set_var("XDG_CONFIG_HOME", &dir) };
    });
}

struct Cleanup(PathBuf);

impl Drop for Cleanup {
    fn drop(&mut self) {
        let _ = Command::new("bun").arg(repo().join("src/cli.ts")).arg("stop").arg(&self.0).current_dir(repo()).output();
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The site's process id from its `serve.json`, once written.
fn site_pid(site: &Path) -> u32 {
    let serve = site.join(".rubric/serve.json");
    let mut pid = None;
    wait_for("serve.json with a pid", || {
        pid = std::fs::read_to_string(&serve).ok()
            .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
            .and_then(|v| v["pid"].as_u64());
        pid.is_some()
    });
    pid.unwrap() as u32
}

/// The app with its post open on a real client to `site`, as at start.
fn app_on(site: &Path) -> (rubric_app::state::State, u32) {
    let (tx, rx) = mpsc::channel::<Incoming>();
    let client = Client::start(&repo(), site, true, move |m| {
        let _ = tx.send(m);
    })
    .expect("the server starts");
    let bridge = client.pid().unwrap();
    let mut s = rubric_app::state::State::open_folder(site.to_path_buf());
    rubric_app::state::connected(&mut s, client);
    let req = s.pages_req.expect("connected asks rubric/pages");
    let answer = next(&rx, "rubric/pages", |m| match m {
        Incoming::Response { id, .. } if *id == req => Some(m.clone()),
        _ => None,
    });
    assert!(rubric_app::state::incoming(&mut s, answer));
    assert!(!s.waiting_for_page, "a post is open");
    (s, bridge)
}

#[test]
#[ignore = "starts Bun, a site process and Hugo"]
fn closing_the_app_stops_its_sites_process_and_hugo_unless_another_editor_is_on_it() {
    let root = std::env::temp_dir().join(format!("rubric-app-close-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let alone = root.join("alone");
    let shared = root.join("shared");
    for site in [&alone, &shared] {
        std::fs::create_dir_all(site).unwrap();
        copy_site(site);
    }
    let _c1 = Cleanup(alone.clone());
    let _c2 = Cleanup(shared.clone());

    // The app alone on its site: closing it stops the site's process and Hugo within a second.
    let (mut s, bridge) = app_on(&alone);
    let pid = site_pid(&alone);
    wait_for("Hugo", || hugo_pid(&alone).is_some());
    let hugo = hugo_pid(&alone).unwrap();
    let t0 = Instant::now();
    rubric_app::state::shut(&mut s);
    while (alive(pid) || alive(hugo) || alive(bridge)) && t0.elapsed() < Duration::from_secs(1) {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(!alive(pid) && !alive(hugo) && !alive(bridge), "the process, Hugo and the bridge are gone within 1 s");
    eprintln!("closing the app: process and Hugo gone in {:?}", t0.elapsed());

    // Another editor on the site (Neovim, say) keeps it running after the app closes.
    let other = Client::start(&repo(), &shared, true, |_| {}).expect("the server starts");
    let pid = site_pid(&shared);
    wait_for("Hugo", || hugo_pid(&shared).is_some());
    let hugo = hugo_pid(&shared).unwrap();
    let (mut s, _) = app_on(&shared);
    rubric_app::state::shut(&mut s);
    std::thread::sleep(Duration::from_millis(1500));
    assert!(alive(pid) && alive(hugo), "the other editor keeps the process and Hugo");
    // That editor leaving as the app does stops them.
    other.notify("rubric/leave", serde_json::Value::Null);
    other.stop();
    wait_for("the shared site's process and Hugo to stop", || !alive(pid) && !alive(hugo));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
#[ignore = "starts Bun, a site process and Hugo"]
fn the_drafter_answers_carry_each_models_steps_and_the_drafter_in_parts() {
    let site = std::env::temp_dir().join(format!("rubric-app-drafter-{}", std::process::id()));
    std::fs::create_dir_all(&site).unwrap();
    let _cleanup = Cleanup(site.clone());
    copy_site(&site);
    let (tx, rx) = mpsc::channel::<Incoming>();
    let client = Client::start(&repo(), &site, true, move |m| {
        let _ = tx.send(m);
    })
    .expect("the server starts");
    let pid = client.pid().unwrap();
    let answer = |id: i64, what: &str| next(&rx, what, |m| match m {
        Incoming::Response { id: got, result } if *got == id => Some(result.clone().unwrap()),
        _ => None,
    });

    // Claude Code's models, each with its steps least first, and the default drafter in parts.
    let id = client.request("rubric/drafter", json!({ "harness": "claude" }));
    let v = answer(id, "rubric/drafter");
    let kept = rubric_app::draft::Kept::parse(&v).expect("models");
    assert!(!kept.models.is_empty());
    for m in &kept.models {
        let steps = kept.steps.get(m).unwrap_or_else(|| panic!("{m} has its steps"));
        assert!(steps.len() >= 2, "{m}: {steps:?}");
        assert_eq!(steps.first().map(String::as_str), Some("low"), "least first");
    }
    // The drafter in parts: under the stub, the stand-in, which drafts whatever is set.
    let note = rubric_app::draft::Drafter::parse(&v["note"]).expect("the drafter in parts");
    assert!(note.stand_in, "{v}");

    // Setting one answers with the drafter in parts too.
    let id = client.request("rubric/setDrafter", json!({ "harness": "claude", "model": "sonnet", "effort": "high" }));
    let v = answer(id, "rubric/setDrafter");
    assert!(v.get("error").is_none(), "{v}");
    let set = rubric_app::draft::Drafter::parse(&v["note"]).expect("the drafter set, in parts");
    assert!(set.stand_in, "{v}");

    client.stop();
    wait_for("the server's process to end", || !alive(pid));
}

#[test]
#[ignore = "starts Bun, a site process and Hugo"]
fn a_click_posted_to_the_relay_moves_the_apps_caret_to_that_line() {
    use std::io::{Read, Write};
    let site = std::env::temp_dir().join(format!("rubric-app-click-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&site);
    std::fs::create_dir_all(&site).unwrap();
    let _cleanup = Cleanup(site.clone());
    copy_site(&site);
    let file = std::fs::read_to_string(site.join("pages/posts/long.md")).unwrap();
    let line = file.lines().position(|l| l == "## The walk out of town").unwrap() as u32;

    let (tx, rx) = mpsc::channel::<Incoming>();
    let client = Client::start(&repo(), &site, true, move |m| {
        let _ = tx.send(m);
    })
    .expect("the server starts");
    let mut s = rubric_app::state::State::open_folder(site.clone());
    rubric_app::state::connected(&mut s, client);
    let req = s.pages_req.expect("connected asks rubric/pages");
    let answer = next(&rx, "rubric/pages", |m| match m {
        Incoming::Response { id, .. } if *id == req => Some(m.clone()),
        _ => None,
    });
    assert!(rubric_app::state::incoming(&mut s, answer));
    let before = s.edit.text.clone();
    // The server has the post open once it says its page.
    next(&rx, "rubric/page", |m| matches!(m, Incoming::Notification { method, .. } if method == "rubric/page").then_some(()));

    // What rubric-live.js posts on a click in the page.
    let serve: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(site.join(".rubric/serve.json")).unwrap()).unwrap();
    let port = serve["relay"].as_u64().unwrap() as u16;
    let body = json!({ "source": "posts/long.md", "line": line }).to_string();
    let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
    write!(stream, "POST /click HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
    let mut reply = String::new();
    let _ = stream.read_to_string(&mut reply);
    assert!(reply.starts_with("HTTP/1.1 204"), "{reply}");

    let clicked = next(&rx, "rubric/clicked", |m| match m {
        Incoming::Notification { method, .. } if method == "rubric/clicked" => Some(m.clone()),
        _ => None,
    });
    assert!(rubric_app::state::incoming(&mut s, clicked));
    let caret = s.edit.range().1;
    assert!(s.edit.text[caret..].starts_with("## The walk out of town"), "the caret is at the heading's start");
    assert_eq!(s.edit.text, before);
    rubric_app::state::shut(&mut s);
}

/// Every message from the server handed to the app until `done` holds, within 20 s.
fn pump_until(rt: &mut rune::Runtime<rubric_app::state::State>, rx: &mpsc::Receiver<Incoming>, what: &str, done: impl Fn(&rubric_app::state::State) -> bool) {
    let end = Instant::now() + Duration::from_secs(20);
    while !done(&rt.state) {
        assert!(Instant::now() < end, "timed out waiting for {what}");
        if let Ok(m) = rx.recv_timeout(Duration::from_millis(50)) {
            rt.update(|s, tx| {
                rubric_app::state::incoming(s, m);
                rubric_app::state::follow_up(s, tx);
            });
        }
    }
}

#[test]
#[ignore = "starts Bun, a site process and Hugo"]
fn a_new_page_joins_the_header_follows_its_name_and_leaves_when_deleted() {
    let site = std::env::temp_dir().join(format!("rubric-app-s27-pages-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&site);
    std::fs::create_dir_all(&site).unwrap();
    let _cleanup = Cleanup(site.clone());
    copy_site(&site);
    let rubric = site.join("rubric.md");
    let start = "::: theme paper\n\n::: header\n- [Posts](/posts/)\n:::\n\n<!-- kept -->\n\n::: footer\n- [RSS](/index.xml)\n:::\n";
    std::fs::write(&rubric, start).unwrap();
    let with = |links: &str| format!("::: theme paper\n\n::: header\n- [Posts](/posts/){links}\n:::\n\n<!-- kept -->\n\n::: footer\n- [RSS](/index.xml)\n:::\n");
    let read = |p: &Path| std::fs::read_to_string(p).unwrap_or_default();
    let long = site.join("pages/posts/long.md");

    let (tx, rx) = mpsc::channel::<Incoming>();
    let client = Client::start(&repo(), &site, true, move |m| {
        let _ = tx.send(m);
    })
    .expect("the server starts");
    let pid = client.pid().unwrap();
    let mut s = rubric_app::state::State::open(long.clone(), read(&long));
    s.width = 1000.0;
    s.height = 700.0;
    rubric_app::state::connected(&mut s, client);
    let mut rt = rune::Runtime::with_text(s, rubric_app::view, (1000.0, 700.0), rune::Env::new(false, 1.0), rubric_app::fonts::text_system());
    rt.on_key = Some(rubric_app::editor::window_key);
    rt.frame(0.0);

    // New page: a draft under pages/ with no date, in the header as Untitled.
    rt.update(|s, tx| assert!(rubric_app::posts::new_page(s, tx)));
    let untitled = site.join("pages/untitled.md");
    assert_eq!(rt.state.path, untitled);
    let want = with("\n- [Untitled](/untitled/)");
    pump_until(&mut rt, &rx, "the new page in the header", |_| read(&rubric) == want);

    // Named and left: the file moves to its name and its link follows.
    rt.update(|s, tx| {
        s.post.front_matter_mut().unwrap().set_title("About");
        rubric_app::state::details_changed(s, tx);
    });
    let back = long.clone();
    rt.update(move |s, tx| assert!(rubric_app::state::switch_document(s, back, tx)));
    let about = site.join("pages/about.md");
    assert!(about.is_file() && !untitled.exists());
    let want = with("\n- [About](/about/)");
    pump_until(&mut rt, &rx, "the link moved to /about/", |_| read(&rubric) == want);

    // Renamed from its menu (the file stays): the label follows.
    let p = about.clone();
    rt.update(move |s, tx| assert!(rubric_app::posts::rename_post(s, p, "About me", tx)));
    let want = with("\n- [About me](/about/)");
    pump_until(&mut rt, &rx, "the label follows the title", |_| read(&rubric) == want);

    // Deleted: its link goes, and rubric.md is as it was, byte for byte.
    let p = about.clone();
    rt.update(move |s, tx| assert!(rubric_app::posts::delete_post(s, p, tx)));
    pump_until(&mut rt, &rx, "the link gone", |_| read(&rubric) == start);

    rubric_app::state::shut(&mut rt.state);
    wait_for("the server's process to end", || !alive(pid));
}

#[test]
#[ignore = "starts Bun, a site process and Hugo"]
fn rubric_turns_parts_on_and_off_and_sets_where_they_show_in_its_open_text() {
    let site = std::env::temp_dir().join(format!("rubric-app-s28-layout-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&site);
    std::fs::create_dir_all(&site).unwrap();
    let _cleanup = Cleanup(site.clone());
    copy_site(&site);
    let rubric = site.join("rubric.md");
    let start = "::: theme paper\n\n::: header\n- [Posts](/posts/)\n:::\n\n<!-- kept -->\n\n::: banner\nA notice.\n:::\n";
    std::fs::write(&rubric, start).unwrap();
    let read = |p: &Path| std::fs::read_to_string(p).unwrap_or_default();
    let long = site.join("pages/posts/long.md");

    let (tx, rx) = mpsc::channel::<Incoming>();
    let client = Client::start(&repo(), &site, true, move |m| {
        let _ = tx.send(m);
    })
    .expect("the server starts");
    let pid = client.pid().unwrap();
    let mut s = rubric_app::state::State::open(long.clone(), read(&long));
    s.width = 1000.0;
    s.height = 700.0;
    rubric_app::state::connected(&mut s, client);
    let mut rt = rune::Runtime::with_text(s, rubric_app::view, (1000.0, 700.0), rune::Env::new(false, 1.0), rubric_app::fonts::text_system());
    rt.on_key = Some(rubric_app::editor::window_key);
    rt.poll = Some(rubric_app::state::poll);
    rt.frame(0.0);

    rt.update(|s, tx| rubric_app::rubric::open(s, tx));
    pump_until(&mut rt, &rx, "the frame", |s| s.rubric.frame.is_some());
    assert_eq!(rt.state.path, rubric);
    assert_eq!(rt.state.edit.text, start, "Rubric is rubric.md whole");
    let banner = rt.state.rubric.frame.as_ref().unwrap().part("banner").unwrap().clone();
    assert!(banner.on && banner.holds_writing);

    // In List, Breadcrumbs on: its line at the end of the open text, every byte before it kept.
    rt.update(|s, tx| rubric_app::rubric::set_view(s, rubric_app::rubric::View::List, tx));
    rt.update(|s, tx| rubric_app::rubric::toggle_part(s, "breadcrumbs", tx));
    pump_until(&mut rt, &rx, "breadcrumbs in the open text", |s| s.edit.text.contains("::: breadcrumbs"));
    assert!(rt.state.edit.text.starts_with(start));
    pump_until(&mut rt, &rx, "the frame again", |s| s.rubric.frame.as_ref().and_then(|f| f.part("breadcrumbs")).is_some_and(|p| p.line.is_some()));

    // The banner on home only: on= on its line.
    rt.update(|s, _| rubric_app::rubric::choose_scope(s, "banner", "home"));
    pump_until(&mut rt, &rx, "the banner's scope", |s| s.edit.text.contains("::: banner on=home\n"));
    rt.update(|s, _| assert!(rubric_app::state::save(s)));
    let saved = read(&rubric);
    assert_eq!(saved, format!("{start}\n::: breadcrumbs\n").replace("::: banner\n", "::: banner on=home\n"));

    // Breadcrumbs off again: saved when the app shuts.
    rt.update(|s, tx| rubric_app::rubric::toggle_part(s, "breadcrumbs", tx));
    pump_until(&mut rt, &rx, "breadcrumbs gone from the open text", |s| !s.edit.text.contains("breadcrumbs"));

    rubric_app::state::shut(&mut rt.state);
    assert!(!read(&rubric).contains("breadcrumbs"), "saved when the app shuts");
    wait_for("the server's process to end", || !alive(pid));
}

#[test]
#[ignore = "starts Bun, a site process and Hugo"]
fn a_frame_part_drafted_in_rubric_is_kept_in_the_place_of_the_header() {
    use rubric_app::draft::{self, What};

    let site = std::env::temp_dir().join(format!("rubric-app-s7-frame-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&site);
    std::fs::create_dir_all(&site).unwrap();
    let _cleanup = Cleanup(site.clone());
    copy_site(&site);
    let rubric = site.join("rubric.md");
    let start = "::: theme paper\n\n::: header\n- [Posts](/posts/)\n:::\n\n<!-- kept -->\n";
    std::fs::write(&rubric, start).unwrap();
    let read = |p: &Path| std::fs::read_to_string(p).unwrap_or_default();
    let long = site.join("pages/posts/long.md");

    let (tx, rx) = mpsc::channel::<Incoming>();
    let client = Client::start(&repo(), &site, true, move |m| {
        let _ = tx.send(m);
    })
    .expect("the server starts");
    let pid = client.pid().unwrap();
    let mut s = rubric_app::state::State::open(long.clone(), read(&long));
    s.width = 1000.0;
    s.height = 700.0;
    rubric_app::state::connected(&mut s, client);
    let mut rt = rune::Runtime::with_text(s, rubric_app::view, (1000.0, 700.0), rune::Env::new(false, 1.0), rubric_app::fonts::text_system());
    rt.on_key = Some(rubric_app::editor::window_key);
    rt.poll = Some(rubric_app::state::poll);
    rt.frame(0.0);

    // The server says which parts can change.
    rt.update(|s, tx| rubric_app::rubric::open(s, tx));
    pump_until(&mut rt, &rx, "the frame", |s| s.rubric.frame.is_some());
    let f = rt.state.rubric.frame.clone().unwrap();
    assert!(f.part("header").unwrap().changeable && f.part("sidebar").unwrap().changeable);
    assert!(!f.part("search").unwrap().changeable);

    // A `new:` block typed at rubric.md's end.
    assert_eq!(rt.state.path, rubric);
    rt.update(|s, _| {
        let end = s.edit.text.len();
        s.edit.set_caret(end);
        s.edit.insert("\n::: new: header with a big title\n:::\n");
        rubric_app::state::changed(s);
    });
    let line = 8;
    assert_eq!(rubric_app::position::line_range(&rt.state.edit.text, line).len(), "::: new: header with a big title".len());
    let text = "::: new: header with a big title".to_string();
    rt.update(|s, _| {
        draft::send(s, "rubric/draft", What::Build, line, text.clone(), draft::params(Some("build"), &s.uri, line));
    });
    let ready = next(&rx, "the frame draft ready", |m| match m {
        Incoming::Notification { method, params } if method == "rubric/drafted" && params["status"] != "drafting" => Some(params.clone()),
        _ => None,
    });
    assert_eq!(ready["status"], "ready", "{ready}");
    let name = ready["name"].as_str().unwrap().to_string();

    // Kept: the open text has its block, with the header's links, and no header.
    rt.update(|s, _| {
        draft::send(s, "rubric/draft", What::Act, line, text.clone(), json!({ "uri": s.uri, "line": line, "action": "keep", "global": false }));
    });
    pump_until(&mut rt, &rx, "the kept part in the open text", |s| !s.edit.text.contains("::: new:"));
    assert_eq!(rt.state.edit.text, format!("::: theme paper\n\n<!-- kept -->\n\n::: {name}\n- [Posts](/posts/)\n:::\n"));
    assert!(site.join("parts").join(&name).join("part.yaml").exists());

    rubric_app::state::shut(&mut rt.state);
    wait_for("the server's process to end", || !alive(pid));
}

#[test]
#[ignore = "starts Bun, a site process and Hugo"]
fn parts_lists_the_sites_own_previews_a_part_alone_and_removes_one_by_name() {
    let site = std::env::temp_dir().join(format!("rubric-app-s7-parts-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&site);
    std::fs::create_dir_all(&site).unwrap();
    let _cleanup = Cleanup(site.clone());
    copy_site(&site);
    let part = site.join("parts/tide-table");
    std::fs::create_dir_all(&part).unwrap();
    std::fs::write(part.join("part.yaml"), "name: tide-table\ndescription: A table of the tides.\nchildren: true\nbody: |\n  High at six.\n").unwrap();
    std::fs::write(part.join("part.html"), "<div class=\"part part-tide-table\">{{ .inner }}</div>\n").unwrap();
    std::fs::write(part.join("part.css"), ".part-tide-table { color: var(--ink); }\n").unwrap();
    std::fs::create_dir_all(site.join(".rubric/logs")).unwrap();
    std::fs::write(site.join(".rubric/logs/drafts.jsonl"), "{\"id\":\"a\",\"words\":\"when the water comes in\",\"status\":\"ready\",\"name\":\"tide-table\",\"outcome\":\"kept for the site\",\"started\":\"2026-11-20T10:00:00.000Z\",\"seconds\":5}\n").unwrap();
    let read = |p: &Path| std::fs::read_to_string(p).unwrap_or_default();
    let long = site.join("pages/posts/long.md");

    let (tx, rx) = mpsc::channel::<Incoming>();
    let client = Client::start(&repo(), &site, true, move |m| {
        let _ = tx.send(m);
    })
    .expect("the server starts");
    let pid = client.pid().unwrap();
    let mut s = rubric_app::state::State::open(long.clone(), read(&long));
    s.width = 1000.0;
    s.height = 700.0;
    rubric_app::state::connected(&mut s, client);
    let mut rt = rune::Runtime::with_text(s, rubric_app::view, (1000.0, 700.0), rune::Env::new(false, 1.0), rubric_app::fonts::text_system());
    rt.on_key = Some(rubric_app::editor::window_key);
    rt.poll = Some(rubric_app::state::poll);
    rt.frame(0.0);
    pump_until(&mut rt, &rx, "the page's address", |s| s.page_url.is_some());

    // The list: the site's own first, with the words it was asked with.
    rt.update(|s, tx| rubric_app::parts::open(s, tx));
    pump_until(&mut rt, &rx, "the list", |s| !s.parts.all.is_empty());
    let first = rt.state.parts.all[0].clone();
    assert_eq!(first.name, "tide-table");
    assert_eq!(first.kind, rubric_app::parts::Kind::Own);
    assert_eq!(first.words.as_deref(), Some("when the water comes in"));
    assert!(rt.state.parts.all.iter().all(|e| !e.frame), "frame parts are Rubric's");

    // Selected: the page shows its preview, drawn alone with its body.
    rt.update(|s, tx| rubric_app::parts::select(s, Some("tide-table".into()), tx));
    pump_until(&mut rt, &rx, "the preview on the page", |s| s.parts.shown.is_some());
    let preview = site.join("content/posts/rubric-part/index.md");
    assert!(read(&preview).contains("High at six."));
    // Closed: the preview goes.
    rt.update(|s, tx| rubric_app::parts::leave(s, tx));
    pump_until(&mut rt, &rx, "the preview gone", |_| !preview.exists());

    // Remove by name: the part goes to the record and out of the list.
    rt.update(|s, tx| rubric_app::parts::open(s, tx));
    pump_until(&mut rt, &rx, "the list again", |s| s.parts.all.iter().any(|e| e.name == "tide-table"));
    rt.update(|s, tx| {
        rubric_app::parts::open_menu(s, "tide-table", tx);
        rubric_app::look::act(s, rubric_app::parts::MENU, rubric_app::panel::Taken::Chose("remove".into()), tx);
        rubric_app::look::act(s, rubric_app::parts::CONFIRM, rubric_app::panel::Taken::Chose("remove".into()), tx);
    });
    pump_until(&mut rt, &rx, "the list without it", |s| !s.parts.all.is_empty() && !s.parts.all.iter().any(|e| e.name == "tide-table"));
    assert!(!part.exists());
    assert!(std::fs::read_dir(site.join(".rubric/logs/removed")).unwrap().count() == 1);

    rubric_app::state::shut(&mut rt.state);
    wait_for("the server's process to end", || !alive(pid));
}

#[test]
#[ignore = "starts Bun, a site process and Hugo"]
fn publish_with_the_draft_included_clears_draft_on_disk_first_and_left_out_changes_nothing() {
    let site = std::env::temp_dir().join(format!("rubric-app-publish-draft-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&site);
    std::fs::create_dir_all(&site).unwrap();
    let _cleanup = Cleanup(site.clone());
    copy_site(&site);
    let draft = site.join("pages/posts/unfinished.md");
    let text = "---\ntitle: Unfinished walk\ndate: 2099-01-01\ndraft: true\n---\n\nNot yet.\n";
    std::fs::write(&draft, text).unwrap();

    let (tx, rx) = mpsc::channel::<Incoming>();
    let client = Client::start(&repo(), &site, true, move |m| {
        let _ = tx.send(m);
    })
    .expect("the server starts");
    let bridge = client.pid().unwrap();
    let mut s = rubric_app::state::State::open_folder(site.to_path_buf());
    rubric_app::state::connected(&mut s, client);
    let req = s.pages_req.expect("connected asks rubric/pages");
    let answer = next(&rx, "rubric/pages", |m| match m {
        Incoming::Response { id, .. } if *id == req => Some(m.clone()),
        _ => None,
    });
    assert!(rubric_app::state::incoming(&mut s, answer));
    assert_eq!(s.path.file_name(), draft.file_name(), "the newest post, the draft, is open");
    assert!(rubric_app::publish::open_draft(&s).is_some());
    let published = site.join("public/posts/unfinished/index.html");
    let run = |s: &mut rubric_app::state::State| {
        rubric_app::publish::run(s);
        assert!(s.publish.running());
        let end = Instant::now() + Duration::from_secs(30);
        while s.publish.running() {
            let m = rx.recv_timeout(end.saturating_duration_since(Instant::now())).expect("the publish answers");
            rubric_app::state::incoming(s, m);
        }
        assert_eq!(s.publish.outcome, rubric_app::publish::Outcome::Done);
    };

    // Left out: the file is as it was and the folder has no page for it.
    run(&mut s);
    assert_eq!(std::fs::read_to_string(&draft).unwrap(), text);
    assert!(site.join("public/index.html").is_file());
    assert!(!published.exists());

    // Included: `draft: true` is gone from the file, and the page is published.
    s.publish.include = true;
    run(&mut s);
    let after = std::fs::read_to_string(&draft).unwrap();
    assert!(!after.contains("draft:") && after.contains("Not yet."), "{after}");
    assert!(published.is_file());

    rubric_app::state::shut(&mut s);
    wait_for("the bridge to end", || !alive(bridge));
}

/// Every message from the server handed to the app for `dur`.
fn pump_for(rt: &mut rune::Runtime<rubric_app::state::State>, rx: &mpsc::Receiver<Incoming>, dur: Duration) {
    let end = Instant::now() + dur;
    while let Some(left) = end.checked_duration_since(Instant::now()) {
        if let Ok(m) = rx.recv_timeout(left.min(Duration::from_millis(50))) {
            rt.update(|s, tx| {
                rubric_app::state::incoming(s, m);
                rubric_app::state::follow_up(s, tx);
            });
        }
    }
}

#[test]
#[ignore = "starts Bun, a site process and Hugo"]
fn the_publish_dot_stays_lit_after_a_saved_edit_and_clears_on_republish_to_vercel() {
    use rubric_app::publish::{self, Ask, Outcome, Target};
    use rubric_app::state;
    let site = std::env::temp_dir().join(format!("rubric-app-publish-dot-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&site);
    std::fs::create_dir_all(&site).unwrap();
    let _cleanup = Cleanup(site.clone());
    copy_site(&site);
    let walk = site.join("pages/posts/walk.md");
    std::fs::write(&walk, "---\ntitle: Walk\ndate: 2099-02-01\n---\n\nBody.\n").unwrap();
    let draft = site.join("pages/posts/long.md");

    let (tx, rx) = mpsc::channel::<Incoming>();
    let client = Client::start(&repo(), &site, true, move |m| {
        let _ = tx.send(m);
    })
    .expect("the server starts");
    let pid = client.pid().unwrap();
    let mut s = state::State::open(walk.clone(), std::fs::read_to_string(&walk).unwrap());
    s.width = 1000.0;
    s.height = 700.0;
    state::connected(&mut s, client);
    let mut rt = rune::Runtime::with_text(s, rubric_app::view, (1000.0, 700.0), rune::Env::new(false, 1.0), rubric_app::fonts::text_system());
    rt.on_key = Some(rubric_app::editor::window_key);
    rt.frame(0.0);

    // Publish's state, asked fresh by opening the window, then the window closed.
    let open_publish = |rt: &mut rune::Runtime<state::State>| {
        rt.state.publish.counts = None;
        rt.update(|s, _| publish::toggle(s));
        pump_until(rt, &rx, "rubric/publishState", |s| s.publish.counts.is_some());
        let snap = publish::snapshot(&rt.state);
        rt.update(|s, _| publish::toggle(s));
        snap
    };
    let republish = |rt: &mut rune::Runtime<state::State>| {
        rt.update(|s, tx| publish::asked(s, Ask::Publish, tx));
        assert!(rt.state.publish.running());
        pump_until(rt, &rx, "the publish to answer", |s| !s.publish.running());
        assert_eq!(rt.state.publish.outcome, Outcome::Done);
        // The server's status after the publish, and any after it, leave it clear.
        pump_for(rt, &rx, Duration::from_millis(800));
        assert!(!publish::toolbar_dot(&rt.state));
    };
    let type_and_save = |rt: &mut rune::Runtime<state::State>| {
        rt.ime(rune::Ime::Commit("More. ".into()));
        rt.frame(1.0 / 60.0);
        // As autosave does: the server has drawn the typed text, from the editor, before the save.
        pump_for(rt, &rx, Duration::from_millis(800));
        assert!(!state::clean(&rt.state));
        rt.update(|s, _| assert!(state::save(s)));
        assert!(state::clean(&rt.state));
    };

    // Published to Vercel: no dot, and the record keeps what went.
    assert!(open_publish(&mut rt).vercel_ready);
    rt.update(|s, tx| publish::asked(s, Ask::Target(Target::Vercel), tx));
    republish(&mut rt);
    let record: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(site.join(".rubric/published.json")).unwrap()).unwrap();
    assert!(record["vercel"]["hash"].as_str().is_some_and(|h| !h.is_empty()), "{record}");
    assert!(!open_publish(&mut rt).has_unpublished());

    // A published post edited and saved: lit through the save, after the server's answer, and in Publish.
    type_and_save(&mut rt);
    assert!(std::fs::read_to_string(&walk).unwrap().contains("More. "));
    assert!(publish::toolbar_dot(&rt.state), "lit between the save and the server's answer");
    pump_until(&mut rt, &rx, "the server's status after the save", |s| !s.publish.saved_unanswered);
    assert!(rt.state.publish.vercel_changed);
    pump_for(&mut rt, &rx, Duration::from_millis(800));
    assert!(publish::toolbar_dot(&rt.state), "still lit once the server has answered");
    assert!(open_publish(&mut rt).has_unpublished());

    // Republished: clear again.
    republish(&mut rt);
    assert!(!open_publish(&mut rt).has_unpublished());

    // A draft edited and saved: never lit.
    rt.update(|s, tx| assert!(state::switch_document(s, draft.clone(), tx)));
    pump_until(&mut rt, &rx, "the draft open", |s| !s.waiting_for_page);
    assert!(publish::open_draft(&rt.state).is_some());
    type_and_save(&mut rt);
    assert!(std::fs::read_to_string(&draft).unwrap().contains("More. "));
    assert!(!publish::toolbar_dot(&rt.state));
    pump_for(&mut rt, &rx, Duration::from_millis(800));
    assert!(!publish::toolbar_dot(&rt.state));
    assert!(!rt.state.publish.vercel_changed);

    state::shut(&mut rt.state);
    wait_for("the server's process to end", || !alive(pid));
}

#[test]
#[ignore = "starts Bun, a site process and Hugo"]
fn a_figures_picture_is_altered_shown_as_a_take_and_kept_as_media_with_the_stub() {
    let site = std::env::temp_dir().join(format!("rubric-app-alter-{}", std::process::id()));
    std::fs::create_dir_all(site.join("static/images")).unwrap();
    let _cleanup = Cleanup(site.clone());
    copy_site(&site);
    let made = Command::new("ffmpeg").args(["-v", "error", "-y", "-f", "lavfi", "-i", "testsrc=size=64x48", "-frames:v", "1"])
        .arg(site.join("static/images/plate.png")).status().expect("ffmpeg runs");
    assert!(made.success());
    let post = site.join("pages/posts/long.md");
    let uri = rubric_app::state::file_uri(&post);
    let text = format!("{}\n\n::: figure\n![A plate](/images/plate.png)\n:::\n", std::fs::read_to_string(&post).unwrap());

    let (tx, rx) = mpsc::channel::<Incoming>();
    let client = Client::start(&repo(), &site, true, move |m| {
        let _ = tx.send(m);
    })
    .expect("the server starts");
    let pid = client.pid().unwrap();
    client.notify("textDocument/didOpen", json!({ "textDocument": { "uri": uri, "languageId": "markdown", "version": 1, "text": text } }));
    let line = text.lines().position(|l| l == "::: figure").unwrap() as u32;
    let call = |method: &str, p: serde_json::Value| {
        let id = client.request(method, p);
        next(&rx, method, |m| match m {
            Incoming::Response { id: got, result } if *got == id => Some(result.clone().expect("no error")),
            _ => None,
        })
    };

    let part = call("rubric/part", json!({ "uri": uri, "line": line }));
    let alter = rubric_app::part::Part::parse(&part).and_then(|p| p.alter).expect("a figure offers Alter image…");
    assert!(alter.why.is_none(), "its picture is on disk: {alter:?}");
    assert_eq!(alter.status, "none");

    let started = call("rubric/alter", json!({ "uri": uri, "line": line, "action": "build", "mode": "vector", "prompt": "hills at dusk" }));
    assert_eq!(started["status"], "running", "{started}");
    next(&rx, "rubric/altered", |m| matches!(m, Incoming::Notification { method, .. } if method == "rubric/altered").then_some(()));
    let view = call("rubric/alter", json!({ "uri": uri, "line": line }));
    let ready = rubric_app::part::Alter::parse(&view).expect("a view");
    assert_eq!((ready.status.as_str(), ready.takes, ready.take), ("ready", 1, 1));

    let kept = call("rubric/alter", json!({ "uri": uri, "line": line, "action": "keep" }));
    let replace = kept["replace"].as_str().expect("the line to put in place");
    let name = kept["name"].as_str().unwrap();
    assert_eq!(replace, format!("::: figure media={name}"));
    assert!(site.join(format!("static/media/{name}/media.svg")).is_file(), "kept in static/media");
    assert!(site.join(format!("static/media/{name}/original.png")).is_file(), "with its original");
    assert!(alive(pid));
    client.stop();
}

#[test]
#[ignore = "starts Bun, a site process and Hugo"]
fn a_theme_is_made_rerolled_stepped_and_kept_with_the_stub() {
    isolated_config();
    let site = std::env::temp_dir().join(format!("rubric-app-studio-{}", std::process::id()));
    std::fs::create_dir_all(&site).unwrap();
    let _cleanup = Cleanup(site.clone());
    copy_site(&site);

    let (tx, rx) = mpsc::channel::<Incoming>();
    let client = Client::start(&repo(), &site, true, move |m| {
        let _ = tx.send(m);
    })
    .expect("the server starts");
    let pid = client.pid().unwrap();
    let ask = |params: serde_json::Value| {
        let id = client.request("rubric/studio", params);
        next(&rx, "an answer to rubric/studio", |m| match m {
            Incoming::Response { id: got, result } if *got == id => Some(result.clone().unwrap()),
            _ => None,
        })
    };
    let settled = || loop {
        let d = rubric_app::studio::parse(&ask(json!({}))).expect("a draft");
        if d.status != rubric_app::studio::Status::Drafting {
            break d;
        }
        std::thread::sleep(Duration::from_millis(50));
    };

    let started = ask(json!({ "action": "create", "words": "a teal ledger", "refs": [{ "kind": "image", "value": "/x/ledger.png" }], "fonts": "auto", "ornaments": "subtle" }));
    assert_eq!(started["status"], json!("drafting"), "{started}");
    let one = settled();
    assert_eq!((one.status, one.takes.len(), one.shown), (rubric_app::studio::Status::Ready, 1, Some(1)));
    assert!(site.join(".rubric/hugo/data/sitethemes.json").is_file());

    ask(json!({ "action": "reroll", "note": "wider margins" }));
    let two = settled();
    assert_eq!((two.takes.len(), two.shown), (2, Some(2)));
    let back = rubric_app::studio::parse(&ask(json!({ "action": "take", "to": 1 }))).unwrap();
    assert_eq!(back.shown, Some(1));

    ask(json!({ "action": "name", "name": "Teal ledger" }));
    let kept = ask(json!({ "action": "keep" }));
    assert_eq!(kept["kept"], json!("teal-ledger"), "{kept}");
    assert!(site.join("themes/teal-ledger/palette.yaml").is_file());
    let rubric = std::fs::read_to_string(site.join("rubric.md")).unwrap();
    assert!(rubric.lines().any(|l| l == "::: theme teal-ledger"), "{rubric}");
    assert!(ask(json!({})).is_null(), "the draft is gone once kept");

    client.stop();
    wait_for("the server's process to end", || !alive(pid));
}

#[test]
#[ignore = "starts the stub server"]
fn a_component_is_rerolled_and_a_kept_theme_edited_and_removed_with_the_stub() {
    isolated_config();
    let site = std::env::temp_dir().join(format!("rubric-app-studio-parts-{}", std::process::id()));
    std::fs::create_dir_all(&site).unwrap();
    let _cleanup = Cleanup(site.clone());
    copy_site(&site);

    let (tx, rx) = mpsc::channel::<Incoming>();
    let client = Client::start(&repo(), &site, true, move |m| {
        let _ = tx.send(m);
    })
    .expect("the server starts");
    let pid = client.pid().unwrap();
    let ask = |params: serde_json::Value| {
        let id = client.request("rubric/studio", params);
        next(&rx, "an answer to rubric/studio", |m| match m {
            Incoming::Response { id: got, result } if *got == id => Some(result.clone().unwrap()),
            _ => None,
        })
    };
    let settled = || loop {
        let d = rubric_app::studio::parse(&ask(json!({}))).expect("a draft");
        let busy = d.status == rubric_app::studio::Status::Drafting
            || d.components.iter().any(|(_, c)| c.status == Some(rubric_app::studio::PartStatus::Rerolling));
        if !busy {
            break d;
        }
        std::thread::sleep(Duration::from_millis(50));
    };

    ask(json!({ "action": "create", "words": "a plum ledger", "fonts": "built-in", "ornaments": "none" }));
    let one = settled();
    assert!(one.more.iter().any(|p| p == "timeline"), "More parts come with the draft");
    let take = site.join(".rubric/themes/draft/takes/1");
    ask(json!({ "action": "component", "component": { "part": "table", "action": "reroll", "note": "thinner rules" } }));
    settled();
    assert!(std::fs::read_to_string(take.join("slices/table.css")).unwrap().contains("thinner rules"));
    ask(json!({ "action": "component", "component": { "part": "table", "action": "accept" } }));
    let accepted = settled();
    assert!(accepted.component("table").is_some_and(|c| c.accepted));

    ask(json!({ "action": "name", "name": "Plum ledger" }));
    assert_eq!(ask(json!({ "action": "keep" }))["kept"], json!("plum-ledger"));
    let kept = site.join("themes/plum-ledger");
    let before = std::fs::read(kept.join("slices/table.css")).unwrap();

    // Edit…: the theme as take 1, and Keep writes it back where it was.
    let edited = rubric_app::studio::parse(&ask(json!({ "action": "edit", "slug": "plum-ledger" }))).unwrap();
    assert_eq!((edited.shown, edited.editing.as_deref()), (Some(1), Some("plum-ledger")));
    assert_eq!(ask(json!({ "action": "keep" }))["kept"], json!("plum-ledger"));
    assert_eq!(std::fs::read(kept.join("slices/table.css")).unwrap(), before);

    // Remove…: refused while the line names it.
    assert!(ask(json!({ "action": "remove", "slug": "plum-ledger" })).get("error").is_some());
    assert!(kept.is_dir());

    client.stop();
    wait_for("the server's process to end", || !alive(pid));
}

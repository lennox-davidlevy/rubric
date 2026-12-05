//! Task 5's headless numbers: one typed character in the long post with spans on (CPU of the
//! input and the frame that commits it, as Rune's `long_note` measures), and `markdown::spans`
//! over the whole post.
//!
//! cargo run --release --features bench --bin typing -- [post.md] [--samples 60] [--server] [--picker]

use std::path::PathBuf;
use std::time::Instant;

use rune::{Env, Ime, Runtime};
use rubric_app::state::State;

fn stats(mut v: Vec<f64>) -> (f64, f64, f64) {
    v.sort_by(f64::total_cmp);
    let p95 = v[((v.len() - 1) as f64 * 0.95).round() as usize];
    (v[v.len() / 2], p95, v[v.len() - 1])
}

fn runtime(text: &str, body_caret: usize) -> Runtime<State> {
    let mut s = State::open(PathBuf::from("/nonexistent/long.md"), text.to_string());
    let clamped = body_caret.min(s.edit.text.len());
    s.edit.set_caret(clamped);
    s.width = 1400.0;
    // Spellcheck on, its worker started and its first answer in, as in the app.
    let (to_bench, replies) = std::sync::mpsc::channel();
    let to_bench = std::sync::Mutex::new(to_bench);
    s.spell.reply = Some(std::sync::Arc::new(move |r| {
        let _ = to_bench.lock().unwrap().send(r);
    }));
    rubric_app::spell::start(&mut s);
    let first = replies.recv_timeout(std::time::Duration::from_secs(5)).expect("the spell worker answers");
    rubric_app::spell::reply(&mut s, first);
    let mut rt = Runtime::with_text(s, rubric_app::view, (1400.0, 900.0), Env::new(false, 1.0), rubric_app::fonts::text_system());
    rt.frame(0.0);
    let mut n = 0;
    while n < 240 && rt.frame(1.0 / 120.0) {
        n += 1;
    }
    rt
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let samples: usize = args.iter().position(|a| a == "--samples").and_then(|i| args.get(i + 1)).map_or(60, |s| s.parse().unwrap());
    let post = args.iter().find(|a| !a.starts_with("--") && a.ends_with(".md")).cloned()
        .unwrap_or_else(|| concat!(env!("CARGO_MANIFEST_DIR"), "/../sites/app-slice/pages/posts/long.md").into());
    let text = std::fs::read_to_string(&post).unwrap();
    if cfg!(debug_assertions) {
        eprintln!("typing: a debug build; measure a --release one");
    }
    println!("POST bytes={} words={} lines={}", text.len(), text.split_whitespace().count(), text.lines().count());
    spell_bench(&text);
    // `--picker` measures the theme picker alone.
    if args.iter().any(|a| a == "--picker") {
        picker_bench(&text, samples);
        return;
    }

    let theme = rubric_app::state::marks(&rubric_app::theme::Look::load(None, None, None).palette);
    let mut runs = Vec::new();
    for _ in 0..100 {
        let t = Instant::now();
        let spans = rubric_app::markdown::spans(&text, &theme, &[]);
        runs.push(t.elapsed().as_secs_f64() * 1000.0);
        std::hint::black_box(spans);
    }
    let (median, p95, max) = stats(runs);
    println!("METRIC case=spans metric=wall_ms median={median:.4} p95={p95:.4} max={max:.4} n=100");

    // Sitting 4: opening the 20 KB post split and joined.
    let mut split_join = Vec::new();
    for _ in 0..200 {
        let t = Instant::now();
        let (post, body) = rubric_app::post::split(&text);
        let joined = post.join(&body);
        split_join.push(t.elapsed().as_secs_f64() * 1000.0);
        assert_eq!(joined.len(), text.len());
        std::hint::black_box(joined);
    }
    let (m, p, x) = stats(split_join);
    println!("METRIC case=post_split_join metric=wall_ms median={m:.4} p95={p:.4} max={x:.4} n=200");

    let (_, body_text) = rubric_app::post::split(&text);
    let mid = body_text[..body_text.len() / 2].rfind(' ').unwrap_or(0) + 1;
    let start = body_text.find("Three tellings").unwrap_or(0);
    for (case, at) in [("type_start", start), ("type_mid", mid), ("type_end", body_text.len())] {
        let mut rt = runtime(&text, at);
        for _ in 0..3 {
            rt.ime(Ime::Commit("w".into()));
            rt.frame(1.0 / 120.0);
        }
        let mut cpu = Vec::new();
        let mut wall = Vec::new();
        for i in 0..samples {
            let ch = ["a", "b", "c", " "][i % 4];
            let (c0, t0) = (rune::thread_cpu_ms(), Instant::now());
            rt.ime(Ime::Commit(ch.into()));
            rt.frame(1.0 / 120.0);
            cpu.push(rune::thread_cpu_ms() - c0);
            wall.push(t0.elapsed().as_secs_f64() * 1000.0);
        }
        assert_eq!(rt.state.version as usize, 1 + 3 + samples, "{case}: every key was one change");
        let (m, p, x) = stats(cpu);
        println!("METRIC case={case} metric=cpu_ms median={m:.4} p95={p:.4} max={x:.4} n={samples}");
        let (m, p, x) = stats(wall);
        println!("METRIC case={case} metric=wall_ms median={m:.4} p95={p:.4} max={x:.4} n={samples}");
    }

    // Sitting 7: typing at 200% writing zoom (budget p95 < 0.4 ms).
    {
        let mut rt = runtime(&text, mid);
        rt.update(|s, tx| {
            rubric_app::state::set_writing_zoom(s, 200, Some(tx));
        });
        rt.frame(1.0 / 120.0);
        for _ in 0..3 {
            rt.ime(Ime::Commit("w".into()));
            rt.frame(1.0 / 120.0);
        }
        let mut cpu = Vec::new();
        for i in 0..samples {
            let ch = ["a", "b", "c", " "][i % 4];
            let c0 = rune::thread_cpu_ms();
            rt.ime(Ime::Commit(ch.into()));
            rt.frame(1.0 / 120.0);
            cpu.push(rune::thread_cpu_ms() - c0);
        }
        let (m, p, x) = stats(cpu);
        println!("METRIC case=type_200_pct metric=cpu_ms median={m:.4} p95={p:.4} max={x:.4} n={samples}");
    }

    // Slice 2. Typing on a `new:` line, where the status line is drawn too.
    let new = format!("{text}\n::: new: a tide clock");
    let mut rt = runtime(&new, new.len());
    let mut cpu = Vec::new();
    for i in 0..samples {
        let ch = ["a", "b", "c", " "][i % 4];
        let c0 = rune::thread_cpu_ms();
        rt.ime(Ime::Commit(ch.into()));
        rt.frame(1.0 / 120.0);
        cpu.push(rune::thread_cpu_ms() - c0);
    }
    assert!(rubric_app::draft::line(&rt.state).is_some(), "the status line shows");
    let (m, p, x) = stats(cpu);
    println!("METRIC case=type_new_line metric=cpu_ms median={m:.4} p95={p:.4} max={x:.4} n={samples}");

    // Interface pass, sitting 4: Vim keys on. Typing in Insert mid-post (budget p95 < 1 ms).
    {
        let mut rt = runtime(&text, mid);
        rt.update(|s, _| rubric_app::state::set_vim(s, true));
        rt.key(rune::KeyEvent { key: rune::Key::Text("i".into()), mods: rune::Mods::default() });
        rt.frame(1.0 / 120.0);
        assert_eq!(rt.state.vim.mode, rubric_app::vim::Mode::Insert);
        for _ in 0..3 {
            rt.ime(Ime::Commit("w".into()));
            rt.frame(1.0 / 120.0);
        }
        let mut cpu = Vec::new();
        for i in 0..samples {
            let ch = ["a", "b", "c", " "][i % 4];
            let c0 = rune::thread_cpu_ms();
            rt.ime(Ime::Commit(ch.into()));
            rt.frame(1.0 / 120.0);
            cpu.push(rune::thread_cpu_ms() - c0);
        }
        let (m, p, x) = stats(cpu);
        println!("METRIC case=type_vim_insert metric=cpu_ms median={m:.4} p95={p:.4} max={x:.4} n={samples}");
    }

    // Vim keys on, Normal: one motion key and the frame that draws the block where it lands
    // (`w`, `b`, `j`, `k`, `l`, `h` in turn, mid-post).
    {
        let mut rt = runtime(&text, mid);
        rt.update(|s, _| rubric_app::state::set_vim(s, true));
        rt.frame(1.0 / 120.0);
        let before = rt.state.edit.text.clone();
        let mut cpu = Vec::new();
        for i in 0..samples {
            let k = ["w", "b", "j", "k", "l", "h"][i % 6];
            let c0 = rune::thread_cpu_ms();
            rt.key(rune::KeyEvent { key: rune::Key::Text(k.into()), mods: rune::Mods::default() });
            rt.frame(1.0 / 120.0);
            cpu.push(rune::thread_cpu_ms() - c0);
        }
        assert_eq!(rt.state.edit.text, before, "motions change no text");
        let (m, p, x) = stats(cpu);
        println!("METRIC case=vim_normal_motion metric=cpu_ms median={m:.4} p95={p:.4} max={x:.4} n={samples}");
    }

    // Sitting 25: typing through a problem line in the 20 KB post while other problem underlines sit below.
    {
        let mut with_problems = body_text.clone();
        let insert_at = with_problems[..with_problems.len() / 2].rfind('\n').unwrap_or(0) + 1;
        with_problems.insert_str(insert_at, "::: quote size=huge\nWords.\n:::\n\n");
        let full = format!("---\ntitle: Long\n---\n\n{with_problems}\n::: callout kind=note\nUnclosed.\n");
        let mut rt = runtime(&full, insert_at + 15);
        let uri = rt.state.uri.clone();
        let line1 = rubric_app::position::line_char(&rt.state.edit.text, insert_at).0;
        let line2 = rubric_app::position::line_char(&rt.state.edit.text, rt.state.edit.text.rfind("::: callout").unwrap()).0;
        let shift = rt.state.post.line_offset(&rt.state.edit.text);
        rt.update(move |s, _| {
            rubric_app::state::incoming(
                s,
                rubric_app::lsp::Incoming::Notification {
                    method: "textDocument/publishDiagnostics".into(),
                    params: serde_json::json!({
                        "uri": uri,
                        "version": s.version,
                        "diagnostics": [
                            {
                                "range": { "start": { "line": line1 + shift, "character": 15 }, "end": { "line": line1 + shift, "character": 19 } },
                                "severity": 2,
                                "code": "value-not-allowed",
                                "source": "rubric",
                                "message": "size takes normal, large"
                            },
                            {
                                "range": { "start": { "line": line2 + shift, "character": 0 }, "end": { "line": line2 + shift, "character": 21 } },
                                "severity": 2,
                                "code": "unclosed-block",
                                "source": "rubric",
                                "message": "No closing :::"
                            }
                        ]
                    }),
                },
            );
        });
        rt.frame(1.0 / 120.0);
        let mut cpu = Vec::new();
        for i in 0..samples {
            let ch = ["a", "b", "c", " "][i % 4];
            let c0 = rune::thread_cpu_ms();
            rt.ime(Ime::Commit(ch.into()));
            rt.frame(1.0 / 120.0);
            cpu.push(rune::thread_cpu_ms() - c0);
        }
        let (m, p, x) = stats(cpu);
        println!("METRIC case=type_problem_line metric=cpu_ms median={m:.4} p95={p:.4} max={x:.4} n={samples}");
    }

    // The server's view arriving and the frame that draws the menu; then a key in the open
    // menu and its frame.
    use rubric_app::lsp::Incoming;
    use rune::{Key, KeyEvent, Mods};
    let (mut open, mut moved) = (Vec::new(), Vec::new());
    for i in 0..samples {
        let mut rt = runtime(&new, new.len());
        let (client, sent) = rubric_app::lsp::Client::recording();
        rt.update(|s, _| rubric_app::state::connected(s, client));
        rt.frame(1.0 / 120.0);
        while sent.try_recv().is_ok() {}
        rt.key(KeyEvent { key: Key::Tab, mods: Mods::default() });
        rt.frame(1.0 / 120.0);
        let id = std::iter::from_fn(|| sent.try_recv().ok()).find(|m| m["method"] == "rubric/draft").expect("Tab asks")["id"].as_i64().unwrap();
        let view = serde_json::json!({ "words": "a tide clock", "status": "ready", "name": "tide-clock" });
        let c0 = rune::thread_cpu_ms();
        rt.update(|s, _| {
            rubric_app::state::incoming(s, Incoming::Response { id, result: Ok(view) });
        });
        rt.frame(1.0 / 120.0);
        open.push(rune::thread_cpu_ms() - c0);
        assert!(rt.find("panel-0").is_some(), "the menu is drawn");
        // The entrance settles before the key is timed.
        let mut n = 0;
        while n < 240 && rt.frame(1.0 / 120.0) {
            n += 1;
        }
        let c0 = rune::thread_cpu_ms();
        rt.key(KeyEvent { key: if i % 2 == 0 { Key::Down } else { Key::Up }, mods: Mods::default() });
        rt.frame(1.0 / 120.0);
        moved.push(rune::thread_cpu_ms() - c0);
    }
    let (m, p, x) = stats(open);
    println!("METRIC case=menu_open metric=cpu_ms median={m:.4} p95={p:.4} max={x:.4} n={samples}");
    let (m, p, x) = stats(moved);
    println!("METRIC case=menu_key metric=cpu_ms median={m:.4} p95={p:.4} max={x:.4} n={samples}");

    // Slice 3. A placed part's menu: both answers in and the frame that draws it; then a
    // segment's key, the server's line put in place, and its frame.
    let quote = format!("{text}\n::: quote\nWords.\n:::\n");
    let (_, quote_body) = rubric_app::post::split(&quote);
    let at = quote_body.find("::: quote").unwrap() + "::: quote".len();
    let part = serde_json::json!({ "name": "quote", "kind": "catalog", "uses": { "blocks": 1, "pages": 1 }, "close": 3,
        "settings": [{ "name": "size", "type": "choice", "values": ["normal", "large"], "default": "normal" }, { "name": "cite", "type": "text" }],
        "look": [{ "name": "shadow", "type": "choice", "values": ["none", "soft", "deep"], "default": "none" }] });
    let (mut open, mut set) = (Vec::new(), Vec::new());
    for _ in 0..samples {
        let mut rt = runtime(&quote, at);
        let (client, sent) = rubric_app::lsp::Client::recording();
        rt.update(|s, _| rubric_app::state::connected(s, client));
        rt.frame(1.0 / 120.0);
        while sent.try_recv().is_ok() {}
        rt.key(KeyEvent { key: Key::Tab, mods: Mods::default() });
        rt.frame(1.0 / 120.0);
        let reqs: Vec<serde_json::Value> = std::iter::from_fn(|| sent.try_recv().ok()).collect();
        let asked = reqs.iter().find(|m| m["method"] == "rubric/part").expect("Tab asks part")["id"].as_i64().unwrap();
        let look = reqs.iter().find(|m| m["method"] == "rubric/draft").expect("Tab asks draft")["id"].as_i64().unwrap();
        let c0 = rune::thread_cpu_ms();
        let answer = part.clone();
        rt.update(|s, _| {
            rubric_app::state::incoming(s, Incoming::Response { id: asked, result: Ok(answer) });
            rubric_app::state::incoming(s, Incoming::Response { id: look, result: Ok(serde_json::json!({ "words": "A quote", "of": "quote", "catalog": true })) });
        });
        rt.frame(1.0 / 120.0);
        open.push(rune::thread_cpu_ms() - c0);
        assert!(rt.find("panel-0").is_some(), "the part's menu is drawn");
        let mut n = 0;
        while n < 240 && rt.frame(1.0 / 120.0) {
            n += 1;
        }
        let c0 = rune::thread_cpu_ms();
        rt.key(KeyEvent { key: Key::Right, mods: Mods::default() });
        rt.frame(1.0 / 120.0);
        let asked = std::iter::from_fn(|| sent.try_recv().ok()).find(|m| m["method"] == "rubric/part").expect("Right")["id"].as_i64().unwrap();
        let line = "::: quote size=large";
        rt.update(|s, _| {
            rubric_app::state::incoming(s, Incoming::Response { id: asked, result: Ok(serde_json::json!({ "replace": line })) });
        });
        rt.frame(1.0 / 120.0);
        set.push(rune::thread_cpu_ms() - c0);
        assert!(rt.state.edit.text.contains(line), "the line changed");
    }
    let (m, p, x) = stats(open);
    println!("METRIC case=part_menu_open metric=cpu_ms median={m:.4} p95={p:.4} max={x:.4} n={samples}");
    let (m, p, x) = stats(set);
    println!("METRIC case=part_segment_to_line metric=cpu_ms median={m:.4} p95={p:.4} max={x:.4} n={samples}");

    // Sitting 3: drawer with 500 posts (open + Up/Down), post switch (Return to drawn), and
    // disk-change stat vs read cost.
    drawer_bench(&text, samples);

    // Sitting 17: hover-to-drawn and key-to-drawn, a toolbar button, a menu row, a drawer row.
    hover_bench(&text, samples);

    // Sitting 20: a Down in the site's theme picker, three ways.
    picker_bench(&text, samples);

    if args.iter().any(|a| a == "--server") {
        server(&text, samples);
    }
}

/// The resident set, in MB.
fn rss_mb() -> f64 {
    let statm = std::fs::read_to_string("/proc/self/statm").unwrap_or_default();
    let pages: f64 = statm.split_whitespace().nth(1).and_then(|p| p.parse().ok()).unwrap_or(0.0);
    pages * 4096.0 / 1_048_576.0
}

/// Spellcheck: loading the dictionary, a full check of the post, and the resident memory the
/// worker holds and gives back when it is dropped.
fn spell_bench(text: &str) {
    use rubric_app::spell::{self, Job, Reply, Speller};
    let mut loads = Vec::new();
    for _ in 0..7 {
        let t = Instant::now();
        let sp = Speller::load(&[]);
        loads.push(t.elapsed().as_secs_f64() * 1000.0);
        std::hint::black_box(sp);
    }
    let (m, p, x) = stats(loads);
    println!("METRIC case=spell_load metric=wall_ms median={m:.4} p95={p:.4} max={x:.4} n=7");
    let sp = Speller::load(&[]);
    let mut runs = Vec::new();
    let mut found = Vec::new();
    for _ in 0..100 {
        let t = Instant::now();
        found = spell::check(&sp, text);
        runs.push(t.elapsed().as_secs_f64() * 1000.0);
    }
    let (m, p, x) = stats(runs);
    let words: Vec<&str> = found.iter().map(|f| &text[f.start..f.end]).collect();
    println!("METRIC case=spell_check_post metric=wall_ms median={m:.4} p95={p:.4} max={x:.4} n=100 words={} misses={words:?}", spell::words(text).len());
    drop(sp);
    #[cfg(target_os = "linux")]
    unsafe {
        libc::malloc_trim(0);
    }
    // The worker as the app runs it.
    let before = rss_mb();
    let (out, replies) = std::sync::mpsc::channel();
    let out = std::sync::Mutex::new(out);
    let tx = spell::spawn(None, std::sync::Arc::new(move |r| {
        let _ = out.lock().unwrap().send(r);
    }));
    tx.send(Job::Check { version: 1, text: text.to_string() }).unwrap();
    let got = replies.recv_timeout(std::time::Duration::from_secs(5)).unwrap();
    assert!(matches!(got, Reply::Checked { .. }));
    let loaded = rss_mb();
    drop(tx);
    // The thread ends (its replies with it) once it has dropped the dictionary and trimmed.
    assert!(replies.recv_timeout(std::time::Duration::from_secs(5)).is_err());
    let after = rss_mb();
    println!("METRIC case=spell_rss metric=mb before={before:.2} loaded={loaded:.2} delta={:.2} after_off={after:.2} left={:.2}", loaded - before, after - before);
}

fn drawer_bench(text: &str, samples: usize) {
    use rune::{Key, KeyEvent, Mods};
    use rubric_app::lsp::Incoming;
    use serde_json::json;

    let dir = std::env::temp_dir().join(format!("rubric-drawer-bench-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("pages/posts")).unwrap();
    let p1 = dir.join("pages/posts/one.md");
    let p2 = dir.join("pages/posts/two.md");
    std::fs::write(&p1, text).unwrap();
    let text2 = text.replacen("The long walk", "The second walk", 1);
    std::fs::write(&p2, &text2).unwrap();

    // stat vs read cost on the 20 KB post.
    let (mut stat_us, mut read_us) = (Vec::new(), Vec::new());
    for _ in 0..200 {
        let t = Instant::now();
        let meta = std::fs::metadata(&p1).unwrap();
        std::hint::black_box(rubric_app::state::DiskStamp::from_meta(&meta));
        stat_us.push(t.elapsed().as_secs_f64() * 1e6);
        let t = Instant::now();
        let s = std::fs::read_to_string(&p1).unwrap();
        std::hint::black_box(s);
        read_us.push(t.elapsed().as_secs_f64() * 1e6);
    }
    let (m, p, x) = stats(stat_us);
    println!("METRIC case=disk_stat metric=wall_us median={m:.2} p95={p:.2} max={x:.2} n=200");
    let (m, p, x) = stats(read_us);
    println!("METRIC case=disk_read metric=wall_us median={m:.2} p95={p:.2} max={x:.2} n=200");

    // 500 posts in the drawer: open + key moves.
    let mut pages = vec![json!({
        "uri": rubric_app::state::file_uri(&dir.join("pages/_index.md")),
        "kind": "home",
        "title": "Bench Site",
        "draft": false
    })];
    pages.push(json!({ "uri": rubric_app::state::file_uri(&p1), "kind": "post", "title": "The long walk", "date": "2026-11-27", "draft": false }));
    pages.push(json!({ "uri": rubric_app::state::file_uri(&p2), "kind": "post", "title": "The second walk", "date": "2026-11-26", "draft": true }));
    for i in 0..498 {
        pages.push(json!({
            "uri": format!("file:///tmp/bench/post-{i:03}.md"),
            "kind": "post",
            "title": format!("Post number {i} along the coast path"),
            "date": format!("2025-{:02}-{:02}", (i % 12) + 1, (i % 28) + 1),
            "draft": i % 5 == 0
        }));
    }
    let payload = json!({ "site": "Bench Site", "pages": pages });

    let mut s = State::open(p1.clone(), text.to_string());
    s.width = 1400.0;
    s.height = 900.0;
    let (client, sent) = rubric_app::lsp::Client::recording();
    rubric_app::state::connected(&mut s, client);
    let mut rt = Runtime::with_text(s, rubric_app::view, (1400.0, 900.0), Env::new(false, 1.0), rubric_app::fonts::text_system());
    rt.on_key = Some(rubric_app::editor::window_key);
    rt.frame(0.0);
    while sent.try_recv().is_ok() {}

    // Pre-populate 500 posts then measure open and Up/Down.
    let cmd_o = KeyEvent { key: Key::Command('o'), mods: Mods { cmd: true, ctrl: true, ..Mods::default() } };
    rt.key(cmd_o.clone());
    rt.frame(1.0 / 120.0);
    let req_id = std::iter::from_fn(|| sent.try_recv().ok()).find(|m| m["method"] == "rubric/pages").unwrap()["id"].as_i64().unwrap();
    rt.update(|s, _| { rubric_app::state::incoming(s, Incoming::Response { id: req_id, result: Ok(payload.clone()) }); });
    for _ in 0..40 { rt.frame(1.0 / 120.0); }
    rt.key(KeyEvent { key: Key::Escape, mods: Mods::default() });
    for _ in 0..40 { rt.frame(1.0 / 120.0); }
    while sent.try_recv().is_ok() {}

    let (mut open_500, mut key_500) = (Vec::new(), Vec::new());
    for _ in 0..20 {
        let c0 = rune::thread_cpu_ms();
        rt.key(cmd_o.clone());
        rt.frame(1.0 / 120.0);
        open_500.push(rune::thread_cpu_ms() - c0);
        for _ in 0..30 { rt.frame(1.0 / 120.0); }
        while sent.try_recv().is_ok() {}
        for k in [Key::Down, Key::Down, Key::Up] {
            let c0 = rune::thread_cpu_ms();
            rt.key(KeyEvent { key: k, mods: Mods::default() });
            rt.frame(1.0 / 120.0);
            key_500.push(rune::thread_cpu_ms() - c0);
        }
        rt.key(KeyEvent { key: Key::Escape, mods: Mods::default() });
        for _ in 0..30 { rt.frame(1.0 / 120.0); }
    }
    let (m, p, x) = stats(open_500);
    println!("METRIC case=drawer_500_open metric=cpu_ms median={m:.4} p95={p:.4} max={x:.4} n=20");
    let (m, p, x) = stats(key_500);
    println!("METRIC case=drawer_500_key metric=cpu_ms median={m:.4} p95={p:.4} max={x:.4} n=60");

    // Return on a row to the new post's text drawn (between two 20 KB posts).
    let small_payload = json!({
        "site": "Bench Site",
        "pages": [
            { "uri": rubric_app::state::file_uri(&p1), "kind": "post", "title": "The long walk", "date": "2026-11-27", "draft": false },
            { "uri": rubric_app::state::file_uri(&p2), "kind": "post", "title": "The second walk", "date": "2026-11-26", "draft": false }
        ]
    });
    rt.state.site_pages = rubric_app::state::SitePages::parse(&small_payload);
    let mut sw_wall = Vec::new();
    let mut sw_cpu = Vec::new();
    for i in 0..samples {
        rt.key(cmd_o.clone());
        for _ in 0..30 { rt.frame(1.0 / 120.0); }
        while sent.try_recv().is_ok() {}
        rt.key(KeyEvent { key: if i % 2 == 0 { Key::Down } else { Key::Up }, mods: Mods::default() });
        rt.frame(1.0 / 120.0);
        let (c0, t0) = (rune::thread_cpu_ms(), Instant::now());
        rt.key(KeyEvent { key: Key::Enter, mods: Mods::default() });
        rt.frame(1.0 / 120.0);
        sw_cpu.push(rune::thread_cpu_ms() - c0);
        sw_wall.push(t0.elapsed().as_secs_f64() * 1000.0);
        while sent.try_recv().is_ok() {}
        for _ in 0..30 { rt.frame(1.0 / 120.0); }
    }
    let (m, p, x) = stats(sw_cpu);
    println!("METRIC case=drawer_switch metric=cpu_ms median={m:.4} p95={p:.4} max={x:.4} n={samples}");
    let (m, p, x) = stats(sw_wall);
    println!("METRIC case=drawer_switch metric=wall_ms median={m:.4} p95={p:.4} max={x:.4} n={samples}");

    // View switches (all 6 pane transitions + Ctrl+O in page only) on the 20 KB post.
    let mut switch_frames = Vec::new();
    for ch in ['3', '1', '3', '2', '3', 'o', 'o', '1', '2', '1'] {
        rt.key(KeyEvent { key: Key::Command(ch), mods: Mods { cmd: true, ctrl: true, ..Mods::default() } });
        for _ in 0..120 {
            let c0 = rune::thread_cpu_ms();
            let more = rt.frame(1.0 / 60.0);
            if let Some(slide) = rt.state.view_slide.get()
                && let Some((rect, _)) = rt.presented("page")
            {
                let held = slide.holds_under();
                rubric_app::state::page_presented(&rt.state, rect, 1.0);
                if held && rt.state.view_slide.get().is_none() {
                    rt.update(|_, tx| tx.instant());
                    rt.frame(1.0 / 60.0);
                }
            }
            switch_frames.push(rune::thread_cpu_ms() - c0);
            if !more && rt.state.view_slide.get().is_none() {
                break;
            }
        }
    }
    let (m, p, x) = stats(switch_frames);
    println!("METRIC case=view_switch_frame metric=cpu_ms median={m:.4} p95={p:.4} max={x:.4}");

    let _ = std::fs::remove_dir_all(&dir);
}

/// The site's theme picker open over the long post with 72 themes: a Down, its CPU (the key and
/// the frame that commits it) and the frames to the row drawn, three ways. Idle: each Down after
/// the window has rested. Restyling: each Down two frames after the one before, with the page's
/// `loaded` from the restyle that one started handled between them. Held: a Down every four
/// frames (30 a second at 120 Hz), never resting, as a held key repeats.
fn picker_bench(text: &str, samples: usize) {
    use rune::motion_gate::Run;
    use rune::{Key, KeyEvent, Mods};
    use serde_json::json;
    let down = KeyEvent { key: Key::Down, mods: Mods::default() };
    let up = KeyEvent { key: Key::Up, mods: Mods::default() };
    let settle = |rt: &mut Runtime<State>| { let mut n = 0; while n < 240 && rt.frame(1.0 / 120.0) { n += 1; } };
    let themes: Vec<serde_json::Value> = (0..72)
        .map(|i| json!({ "name": format!("theme-{i:02}"), "description": "Serif on warm paper, wide margins, and a quiet date line.",
            "palette": format!("palette-{i:02}"), "colors": { "paper": "#f7f2e8", "ink": "#2a241c", "accent": "#9a4a22", "muted": "#75675a", "tint": "#efe7d6" } }))
        .collect();
    let palettes: Vec<serde_json::Value> = (0..72)
        .map(|i| json!({ "name": format!("palette-{i:02}"), "scheme": "light", "colors": { "paper": "#f7f2e8", "ink": "#2a241c", "accent": "#9a4a22", "muted": "#75675a", "tint": "#efe7d6" } }))
        .collect();
    let answer = json!({ "themes": themes, "palette": palettes, "pairing": [], "scale": [], "current": { "name": "theme-00" }, "post": true });
    let opened = || {
        let (mut rt, sent, dir, _) = hover_runtime(text);
        rt.state.current_site = Some(dir.clone());
        rt.update(|s, tx| rubric_app::site_theme::open(s, tx));
        rt.frame(1.0 / 120.0);
        let id = std::iter::from_fn(|| sent.try_recv().ok()).find(|m| m["method"] == "rubric/themes").expect("the list is asked")["id"].as_i64().unwrap();
        let a = answer.clone();
        rt.update(|s, _| { rubric_app::state::incoming(s, rubric_app::lsp::Incoming::Response { id, result: Ok(a) }); });
        settle(&mut rt);
        assert_eq!(rt.state.site_theme.rows.len(), 72, "the list is in");
        (rt, sent, dir)
    };
    let row_at = |rt: &Runtime<State>| rubric_app::site_theme::looked_at(&rt.state.site_theme).map(|t| rubric_app::site_theme::row_key(&t.name)).unwrap();
    // Down to row 40 and back, so the list scrolls as it would.
    let key_for = |i: usize| if (i / 40) % 2 == 0 { down.clone() } else { up.clone() };

    for case in ["idle", "restyling", "held"] {
        let (mut rt, sent, dir) = opened();
        let mut cpu = Vec::new();
        for i in 0..samples {
            let c0 = rune::thread_cpu_ms();
            rt.key(key_for(i));
            rt.frame(1.0 / 120.0);
            cpu.push(rune::thread_cpu_ms() - c0);
            let previewed = std::iter::from_fn(|| sent.try_recv().ok()).any(|m| m["method"] == "rubric/previewTheme");
            assert!(previewed, "{case}: each Down restyles the page");
            match case {
                "idle" => settle(&mut rt),
                "restyling" => {
                    rt.frame(1.0 / 120.0);
                    rt.update(|s, _| { rubric_app::state::page_loaded(s, "http://127.0.0.1:1415/"); });
                    rt.frame(1.0 / 120.0);
                }
                _ => for _ in 0..3 { rt.frame(1.0 / 120.0); },
            }
        }
        let mut r = Run::new(rt, 120.0);
        r.step();
        let mut frames = Vec::new();
        for i in 0..8 {
            let from = r.rec.frames;
            r.act("key", |rt| rt.key(key_for(i)));
            let k = row_at(&r.rt);
            match case {
                "idle" => r.play(0.5),
                "restyling" => {
                    r.play(2.0 / 120.0);
                    r.act("loaded", |rt| rt.update(|s, _| { rubric_app::state::page_loaded(s, "http://127.0.0.1:1415/"); }));
                    r.play(0.5);
                }
                _ => r.play(3.0 / 120.0),
            }
            frames.push(frames_to_drawn(&r.rec, &k, from));
        }
        let (m, p, x) = stats(cpu);
        println!("METRIC case=picker_down_{case} metric=cpu_ms median={m:.4} p95={p:.4} max={x:.4} n={samples} frames_to_drawn_max={}", frames.iter().max().copied().unwrap_or(0));
        let _ = std::fs::remove_dir_all(dir);
    }
}

/// Against the real server with the stub resolver, on a copy of `sites/app-slice` in a temporary
/// folder: Tab on a part's line to both answers (`rubric/part`, then `rubric/draft`), and a
/// setting's change to its answer. The app's own part is the numbers above.
fn server(text: &str, samples: usize) {
    use rubric_app::lsp::{Client, Incoming};
    use serde_json::json;
    use std::sync::mpsc;
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_path_buf();
    let site = std::env::temp_dir().join(format!("rubric-measure-{}", std::process::id()));
    std::fs::create_dir_all(site.join("pages/posts")).unwrap();
    for f in ["rubric.md", "hugo.toml"] {
        std::fs::copy(repo.join("sites/app-slice").join(f), site.join(f)).unwrap();
    }
    let post = site.join("pages/posts/long.md");
    let body = format!("{text}\n::: quote\nWords.\n:::\n");
    std::fs::write(&post, &body).unwrap();
    let uri = rubric_app::state::file_uri(&post);
    let (tx, rx) = mpsc::channel::<Incoming>();
    let client = Client::start(&repo, &site, true, move |m| {
        let _ = tx.send(m);
    })
    .expect("the server starts");
    client.notify("textDocument/didOpen", json!({ "textDocument": { "uri": uri, "languageId": "markdown", "version": 1, "text": body } }));
    let line = body.lines().position(|l| l == "::: quote").unwrap() as u32;
    let call = |method: &str, p: serde_json::Value| {
        let id = client.request(method, p);
        loop {
            match rx.recv_timeout(std::time::Duration::from_secs(20)).expect("an answer") {
                Incoming::Response { id: got, result } if got == id => return result.unwrap(),
                _ => {}
            }
        }
    };
    let (mut tab, mut set) = (Vec::new(), Vec::new());
    for i in 0..samples {
        let t = Instant::now();
        let p_id = client.request("rubric/part", json!({ "uri": uri, "line": line }));
        let d_id = client.request("rubric/draft", json!({ "uri": uri, "line": line }));
        let (mut got_p, mut got_d) = (false, false);
        while !(got_p && got_d) {
            if let Incoming::Response { id, result } = rx.recv_timeout(std::time::Duration::from_secs(20)).expect("an answer") {
                if id == p_id {
                    result.unwrap();
                    got_p = true;
                } else if id == d_id {
                    result.unwrap();
                    got_d = true;
                }
            }
        }
        tab.push(t.elapsed().as_secs_f64() * 1000.0);
        let t = Instant::now();
        let value = if i % 2 == 0 { "large" } else { "normal" };
        call("rubric/part", json!({ "uri": uri, "line": line, "set": { "name": "size", "value": value } }));
        set.push(t.elapsed().as_secs_f64() * 1000.0);
    }
    let (m, p, x) = stats(tab);
    println!("METRIC case=server_tab_to_answers metric=wall_ms median={m:.4} p95={p:.4} max={x:.4} n={samples}");
    let (m, p, x) = stats(set);
    println!("METRIC case=server_set metric=wall_ms median={m:.4} p95={p:.4} max={x:.4} n={samples}");
    client.stop();
    let _ = std::process::Command::new("bun").arg(repo.join("src/cli.ts")).arg("stop").arg(&site).current_dir(&repo).output();
    let _ = std::fs::remove_dir_all(&site);
}

/// The frames from an input to its element drawn as it ends, the input's own frame counted as
/// one: the last frame on which the element keyed `key` paints differently from the one before.
fn frames_to_drawn(rec: &rune::motion_gate::Recording, key: &str, from: usize) -> usize {
    let Some(t) = rec.tracks.iter().find(|t| t.path.ends_with(&format!("/{key}"))) else { return 0 };
    let colors = |k: usize| t.paint_at(k).map(|p| p.colors.map(|c| [c.r, c.g, c.b, c.a]));
    let mut last = 0;
    for k in from..rec.frames {
        if colors(k) != colors(k - 1) {
            last = k - from + 1;
        }
    }
    last
}

/// A site of 30 pages, the long post open with a `new:` line at its end, connected.
fn hover_runtime(text: &str) -> (Runtime<State>, std::sync::mpsc::Receiver<serde_json::Value>, std::path::PathBuf, serde_json::Value) {
    use serde_json::json;
    let dir = std::env::temp_dir().join(format!("rubric-hover-bench-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("pages/posts")).unwrap();
    let post = dir.join("pages/posts/one.md");
    let body = format!("{text}\n::: new: a tide clock");
    std::fs::write(&post, &body).unwrap();
    let mut pages = vec![json!({ "uri": rubric_app::state::file_uri(&post), "kind": "post", "title": "The long walk", "date": "2026-11-27", "draft": false })];
    for i in 0..29 {
        pages.push(json!({ "uri": format!("file:///tmp/bench/post-{i:03}.md"), "kind": "post", "title": format!("Post {i}"), "date": "2025-06-01", "draft": false }));
    }
    let mut s = State::open(post, body.clone());
    s.width = 1400.0;
    s.height = 900.0;
    s.edit.set_caret(s.edit.text.len());
    let (client, sent) = rubric_app::lsp::Client::recording();
    rubric_app::state::connected(&mut s, client);
    let mut rt = Runtime::with_text(s, rubric_app::view, (1400.0, 900.0), Env::new(false, 1.0), rubric_app::fonts::text_system());
    rt.on_key = Some(rubric_app::editor::window_key);
    rt.frame(0.0);
    while rt.frame(1.0 / 120.0) {}
    while sent.try_recv().is_ok() {}
    (rt, sent, dir, json!({ "site": "Bench Site", "pages": pages }))
}

fn hover_bench(text: &str, samples: usize) {
    use rubric_app::lsp::Incoming;
    use rune::motion_gate::Run;
    use rune::{Key, KeyEvent, Mods};
    let key = |k: Key| KeyEvent { key: k, mods: Mods::default() };
    let cmd_o = KeyEvent { key: Key::Command('o'), mods: Mods { cmd: true, ctrl: true, ..Mods::default() } };
    let settle = |rt: &mut Runtime<State>| { let mut n = 0; while n < 240 && rt.frame(1.0 / 120.0) { n += 1; } };
    let report = |case: &str, cpu: Vec<f64>, frames: Vec<usize>| {
        let (m, p, x) = stats(cpu);
        let worst = frames.iter().max().copied().unwrap_or(0);
        println!("METRIC case={case} metric=cpu_ms median={m:.4} p95={p:.4} max={x:.4} n={samples} frames_to_drawn_max={worst}");
    };

    // The toolbar's View button: the pointer onto it, and off.
    let (mut rt, _sent, dir, _) = hover_runtime(text);
    let (vx, vy) = rt.find("toolbar-view").unwrap();
    let mut cpu = Vec::new();
    for i in 0..samples {
        let c0 = rune::thread_cpu_ms();
        if i % 2 == 0 { rt.pointer_move(vx, vy) } else { rt.pointer_move(700.0, 450.0) }
        rt.frame(1.0 / 120.0);
        cpu.push(rune::thread_cpu_ms() - c0);
        settle(&mut rt);
    }
    let mut r = Run::new(rt, 120.0);
    r.step();
    let mut frames = Vec::new();
    for i in 0..6 {
        let from = r.rec.frames;
        r.act("hover", |rt| if i % 2 == 0 { rt.pointer_move(vx, vy) } else { rt.pointer_move(700.0, 450.0) });
        r.play(0.5);
        frames.push(frames_to_drawn(&r.rec, "toolbar-view", from));
    }
    report("hover_toolbar", cpu, frames);

    // The pointer still on View while Esc closes its popover: the button as hovered, at once.
    let mut frames = Vec::new();
    for _ in 0..3 {
        r.act("press View", |rt| { rt.pointer_move(vx, vy); rt.pointer_down(vx, vy); rt.pointer_up(vx, vy); });
        r.play(0.5);
        let from = r.rec.frames;
        r.act("Esc", |rt| rt.key(key(Key::Escape)));
        r.play(0.5);
        frames.push(frames_to_drawn(&r.rec, "toolbar-view", from));
    }
    println!("METRIC case=hover_toolbar_after_close metric=frames frames_to_drawn_max={} n=3", frames.iter().max().copied().unwrap_or(0));

    // The drawer's button by its key (Ctrl+O): the button filled, and not.
    let (mut rt, sent, _, payload) = hover_runtime(text);
    rt.key(cmd_o.clone());
    rt.frame(1.0 / 120.0);
    let id = std::iter::from_fn(|| sent.try_recv().ok()).find(|m| m["method"] == "rubric/pages").unwrap()["id"].as_i64().unwrap();
    rt.update(|s, _| { rubric_app::state::incoming(s, Incoming::Response { id, result: Ok(payload.clone()) }); });
    settle(&mut rt);
    rt.key(key(Key::Escape));
    settle(&mut rt);
    let mut cpu = Vec::new();
    for _ in 0..samples {
        let c0 = rune::thread_cpu_ms();
        rt.key(cmd_o.clone());
        rt.frame(1.0 / 120.0);
        cpu.push(rune::thread_cpu_ms() - c0);
        settle(&mut rt);
        while sent.try_recv().is_ok() {}
    }
    let mut r = Run::new(rt, 120.0);
    r.step();
    let mut frames = Vec::new();
    for _ in 0..6 {
        let from = r.rec.frames;
        r.act("ctrl+o", |rt| rt.key(cmd_o.clone()));
        r.play(0.5);
        frames.push(frames_to_drawn(&r.rec, "toolbar-drawer", from));
    }
    report("key_toolbar", cpu, frames);

    // A drawer row: the pointer onto one row, then another; Down from row to row.
    let (mut rt, sent, _, payload) = hover_runtime(text);
    rt.key(cmd_o.clone());
    rt.frame(1.0 / 120.0);
    let id = std::iter::from_fn(|| sent.try_recv().ok()).find(|m| m["method"] == "rubric/pages").unwrap()["id"].as_i64().unwrap();
    rt.update(|s, _| { rubric_app::state::incoming(s, Incoming::Response { id, result: Ok(payload.clone()) }); });
    settle(&mut rt);
    let rows: Vec<(f32, f32)> = (2..6).map(|i| rt.find(&format!("drawer-row-{i}")).unwrap()).collect();
    let mut cpu = Vec::new();
    for i in 0..samples {
        let (x, y) = rows[i % rows.len()];
        let c0 = rune::thread_cpu_ms();
        rt.pointer_move(x - 60.0, y);
        rt.frame(1.0 / 120.0);
        cpu.push(rune::thread_cpu_ms() - c0);
        settle(&mut rt);
    }
    let mut key_cpu = Vec::new();
    rt.pointer_move(1300.0, 20.0);
    settle(&mut rt);
    for i in 0..samples {
        let c0 = rune::thread_cpu_ms();
        rt.key(key(if (i / 3) % 2 == 0 { Key::Down } else { Key::Up }));
        rt.frame(1.0 / 120.0);
        key_cpu.push(rune::thread_cpu_ms() - c0);
        settle(&mut rt);
    }
    let mut r = Run::new(rt, 120.0);
    r.step();
    let (mut frames, mut key_frames) = (Vec::new(), Vec::new());
    for i in 0..4 {
        let (x, y) = rows[i];
        let from = r.rec.frames;
        r.act("hover row", |rt| rt.pointer_move(x - 60.0, y));
        r.play(0.5);
        frames.push(frames_to_drawn(&r.rec, &format!("drawer-row-{}", i + 2), from));
    }
    r.act("away", |rt| rt.pointer_move(1300.0, 20.0));
    r.play(0.5);
    for _ in 0..4 {
        let to = r.rt.state.drawer.selected + 1;
        let from = r.rec.frames;
        r.act("down", |rt| rt.key(key(Key::Down)));
        r.play(0.5);
        key_frames.push(frames_to_drawn(&r.rec, &format!("drawer-row-{to}"), from));
    }
    report("hover_drawer_row", cpu, frames);
    report("key_drawer_row", key_cpu, key_frames);

    // A menu's row: Tab on an empty line opens the insert menu; then the pointer and Down.
    let (mut rt, _sent, _, _) = hover_runtime(text);
    rt.update(|s, _| s.edit.set_caret(s.edit.text.find("\n\n").unwrap() + 1));
    settle(&mut rt);
    rt.update_if(|s, _| rubric_app::state::moved(s));
    settle(&mut rt);
    rt.key(key(Key::Tab));
    settle(&mut rt);
    let keys: Vec<String> = rt.elements().into_iter().filter_map(|e| e.key).filter(|k| k.starts_with("row-")).collect();
    assert!(keys.len() >= 2, "the menu has rows: {keys:?}");
    let at: Vec<(f32, f32)> = keys.iter().map(|k| rt.find(k).unwrap()).collect();
    let mut cpu = Vec::new();
    for i in 0..samples {
        let (x, y) = at[i % 2];
        let c0 = rune::thread_cpu_ms();
        rt.pointer_move(x, y);
        rt.frame(1.0 / 120.0);
        cpu.push(rune::thread_cpu_ms() - c0);
        settle(&mut rt);
    }
    let mut key_cpu = Vec::new();
    for i in 0..samples {
        let c0 = rune::thread_cpu_ms();
        rt.key(key(if i % 2 == 0 { Key::Down } else { Key::Up }));
        rt.frame(1.0 / 120.0);
        key_cpu.push(rune::thread_cpu_ms() - c0);
        settle(&mut rt);
    }
    let mut r = Run::new(rt, 120.0);
    r.step();
    let (mut frames, mut key_frames) = (Vec::new(), Vec::new());
    for i in 0..4 {
        let (x, y) = at[i % 2];
        let from = r.rec.frames;
        r.act("hover row", |rt| rt.pointer_move(x, y));
        r.play(0.5);
        frames.push(frames_to_drawn(&r.rec, &keys[i % 2], from));
    }
    for i in 0..4 {
        let from = r.rec.frames;
        r.act("key", |rt| rt.key(key(if i % 2 == 0 { Key::Down } else { Key::Up })));
        r.play(0.5);
        let on = r.rt.state.panels.last().map(|p| p.active).unwrap_or(0);
        let k = keys.iter().find(|k| r.rt.find(k).is_some() && rubric_app::look::row_key(&r.rt.state.panels.last().unwrap().id, r.rt.state.panels.last().unwrap().rows[on].id().unwrap_or("")) == **k).cloned().unwrap_or_default();
        key_frames.push(frames_to_drawn(&r.rec, &k, from));
    }
    report("hover_menu_row", cpu, frames);
    report("key_menu_row", key_cpu, key_frames);
    let _ = std::fs::remove_dir_all(dir);
}

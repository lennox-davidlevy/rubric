use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use rune::{App, AppSpec};
use rubric_app::lsp::Client;
use rubric_app::page::Page;
use rubric_app::state::{self, State};

enum Target {
    File(PathBuf, String),
    Folder(PathBuf),
    Sites(Vec<rubric_app::sites::SiteRecord>),
}

static OPENED: OnceLock<Target> = OnceLock::new();
const SIZE: (f32, f32) = (1400.0, 900.0);

/// On Linux the page attaches to an X11 window only, so under Wayland the app runs through
/// XWayland: no `WAYLAND_DISPLAY` for the window, X11 for GTK. On NVIDIA, WebKit's GBM/DMABUF
/// transfer fails with `Invalid argument` and draws a blank page, while `WEBKIT_DISABLE_DMABUF_RENDERER=1`
/// disables hardware acceleration and layer caching altogether. `WEBKIT_DMABUF_RENDERER_FORCE_SHM=1`
/// keeps GPU rendering and cached layers and transfers the finished frame over shared memory,
/// unless the environment already chose another mode. The X11 input method is off too (below).
/// Called before any thread starts, which is what makes changing the environment sound.
fn x11_session() {
    // RUBRIC_WAYLAND=1 keeps the window on Wayland, with no page: to compare typing there.
    if !cfg!(target_os = "linux") || std::env::var_os("DISPLAY").is_none() || std::env::var_os("RUBRIC_WAYLAND").is_some() {
        return;
    }
    // SAFETY: the process has one thread here.
    unsafe {
        std::env::remove_var("WAYLAND_DISPLAY");
        std::env::set_var("GDK_BACKEND", "x11");
        if std::env::var_os("WEBKIT_DISABLE_DMABUF_RENDERER").is_none()
            && std::env::var_os("WEBKIT_DMABUF_RENDERER_FORCE_SHM").is_none()
        {
            std::env::set_var("WEBKIT_DMABUF_RENDERER_FORCE_SHM", "1");
        }
        // No X11 input method: Rune turns the window's input method off and on at every focus
        // move between text inputs, and under fcitx5 through XWayland that now and then leaves
        // the app with no keys at all (the findings, slice 3, sitting 4). Composing (Chinese,
        // Japanese, Korean) is lost with it until Rune is fixed; RUBRIC_IME=1 keeps it.
        if std::env::var_os("RUBRIC_IME").is_none() {
            std::env::set_var("XMODIFIERS", "@im=none");
        }
    }
}

fn init() -> State {
    let mut s = match OPENED.get().expect("opened before run") {
        Target::File(path, text) => State::open(path.clone(), text.clone()),
        Target::Folder(dir) => State::open_folder(dir.clone()),
        Target::Sites(list) => State::open_sites(list.clone(), None),
    };
    s.width = SIZE.0;
    s.height = SIZE.1;
    // The app's theme, zooms, and settings from `<config>/app.json`.
    let config = rubric_app::theme::config_dir();
    let wanted = std::env::var("RUBRIC_APP_THEME").ok().filter(|v| !v.is_empty());
    let look = rubric_app::theme::Look::load(config.clone(), wanted, rubric_app::theme::Mode::from_env());
    state::set_look(&mut s, look);
    state::load_saved_zooms(&mut s, config.as_deref());
    state::load_saved_settings(&mut s, config.as_deref());
    s
}

/// For `--snap`: the drawer open on a cooking site with an About page, three tags and posts, the
/// Cooking tag pressed when `tag`.
fn site_scene(s: &mut State, tag: bool) {
    let page = |kind: &str, title: &str, date: Option<&str>, tags: &[&str]| rubric_app::state::PageEntry {
        uri: format!("file:///scene/{}.md", title.to_lowercase().replace(' ', "-")),
        kind: kind.into(),
        title: title.into(),
        date: date.map(str::to_string),
        tags: tags.iter().map(|t| t.to_string()).collect(),
        ..Default::default()
    };
    let tag_row = |name: &str| rubric_app::state::PageEntry {
        uri: format!("tag:{}", rubric_app::state::tag_slug(name)),
        kind: "tag".into(),
        title: name.into(),
        ..Default::default()
    };
    s.site_pages = Some(rubric_app::state::SitePages {
        site: "First Kitchen".into(),
        pages: vec![
            page("home", "First Kitchen", None, &[]),
            page("page", "About", None, &[]),
            page("post", "Burnt rice, again", Some("2026-11-28"), &["Cooking"]),
            page("post", "Teaching a four-year-old to crack eggs", Some("2026-11-24"), &["Raising kids", "Cooking"]),
            page("post", "A recipe app that reads aloud", Some("2026-11-03"), &["Technology"]),
            page("post", "Soup for a week", Some("2026-10-16"), &["Cooking"]),
        ],
        tags: vec![tag_row("Cooking"), tag_row("Raising kids"), tag_row("Technology")],
        tag_pages: Vec::new(),
    });
    s.drawer.open = true;
    s.drawer.tag = tag.then(|| "cooking".into());
    s.drawer.tags_open = tag;
    s.left_cover = rubric_app::drawer::WIDTH;
}

/// For `--snap`: Rubric open on the cooking site, in List when `list`: header (Stays) with its
/// links, a banner on home, footer, sidebar (Right), profiles, cover, date, author, tags, next and
/// previous, and comments with no service. The snap's file must be in a site, whose rubric.md the
/// scene stands in for.
fn rubric_scene(s: &mut State, list: bool) {
    site_scene(s, false);
    s.drawer.open = false;
    s.left_cover = 0.0;
    let text = "::: theme paper\n\n::: header sticky=stays\n- [About](/about/)\n- [Cooking](/tags/cooking/)\n- [Raising kids](/tags/raising-kids/)\n- [Technology](/tags/technology/)\n- [Posts](/posts/)\n:::\n\n::: banner on=home\nChristmas menus are up.\n:::\n\n::: sidebar side=right\n:::\n\n::: cover\n\n::: post-meta\n\n::: author\n:::\n\n::: tags\n\n::: pager\n\n::: comments\n\n::: footer\nWritten in a small kitchen.\n:::\n\n::: social\n- [Instagram](https://instagram.com/firstkitchen)\n:::\n";
    let every = serde_json::json!(["home", "pages", "posts"]);
    let posts = serde_json::json!(["posts"]);
    let line_of = |name: &str| text.split('\n').position(|l| l.starts_with(&format!("::: {name}"))).map(|i| i as u32);
    let part = |name: &str, label: &str, writing: bool, settings: serde_json::Value, post: bool| {
        let line = line_of(name);
        let scope = if name == "banner" { serde_json::json!(["home"]) } else if post { posts.clone() } else { every.clone() };
        serde_json::json!({ "name": name, "label": label, "on": line.is_some(), "holdsWriting": writing, "settings": settings, "line": line,
            "scope": scope, "scopeDefault": if post { posts.clone() } else { every.clone() }, "scopeAllowed": if post { posts.clone() } else { every.clone() } })
    };
    let choice = |name: &str, values: &[&str], value: &str| serde_json::json!([{ "name": name, "type": "choice", "values": values, "default": values[0], "value": value }]);
    let none = serde_json::json!([]);
    let v = serde_json::json!({
        "page": [
            part("header", "Header", true, choice("sticky", &["scrolls", "stays"], "stays"), false),
            part("banner", "Banner", true, none.clone(), false),
            part("footer", "Footer", true, none.clone(), false),
            part("sidebar", "Sidebar", true, choice("side", &["left", "right"], "right"), false),
            part("breadcrumbs", "Breadcrumbs", false, none.clone(), false),
            part("search", "Search", false, none.clone(), false),
            part("theme-switch", "Light and dark", false, none.clone(), false),
            part("social", "Profiles", true, none.clone(), false),
            part("page-contents", "Contents", false, none.clone(), false),
            part("reading-progress", "Progress", false, none.clone(), false),
        ],
        "post": [
            part("cover", "Cover", false, none.clone(), true),
            part("post-meta", "Date", false, none.clone(), true),
            part("author", "Author", true, none.clone(), true),
            part("tags", "Tags", false, none.clone(), true),
            part("share", "Share", false, none.clone(), true),
            part("related", "Related", false, none.clone(), true),
            part("pager", "Next and previous", false, none.clone(), true),
            part("comments", "Comments", false, serde_json::json!([{ "name": "service", "type": "text" }]), true),
        ],
        "links": [
            { "label": "About", "url": "/about/" }, { "label": "Cooking", "url": "/tags/cooking/" },
            { "label": "Raising kids", "url": "/tags/raising-kids/" }, { "label": "Technology", "url": "/tags/technology/" },
            { "label": "Posts", "url": "/posts/" },
        ],
    });
    if let Some(site) = rubric_app::posts::site_root(s) {
        s.path = site.join("rubric.md");
        s.uri = state::file_uri(&s.path);
    }
    s.post = rubric_app::post::Post::Rubric;
    s.title = "Rubric".into();
    s.edit = rune::TextEdit::new(text);
    s.edit.set_caret(text.find("Christmas").unwrap_or(0));
    s.spans = state::spans(s);
    s.rubric.frame = rubric_app::rubric::Frame::parse(&v);
    s.rubric.view = if list { rubric_app::rubric::View::List } else { rubric_app::rubric::View::Text };
    s.rubric.open = list;
    s.rubric.selected = list.then(|| "banner".into());
}

/// For `--snap`: Parts open on the cooking site, the site's own first with the words asked, a
/// variant under its part, some of the catalog's groups, the site's own part selected.
/// The site's theme picker open on four themes, the site's checked; with the sample shown when
/// `sample`.
fn theme_scene(s: &mut State, sample: bool) {
    site_scene(s, false);
    s.drawer.open = false;
    s.left_cover = 0.0;
    let t = |name: &str, about: &str| serde_json::json!({ "name": name, "description": about, "palette": name, "scheme": "light", "colors": { "paper": "#f7f2e8", "ink": "#2a241c", "accent": "#9a4a22" } });
    let v = serde_json::json!({ "themes": [
        t("paper", "Serif on warm paper, wide margins."),
        t("lantern", "Warm type on a dark page."),
        t("ledger", "Plain sans headings over a book serif."),
        t("schematic", "Monospaced headings on blueprint grey."),
    ] });
    let p = &mut s.site_theme;
    p.open = true;
    p.themes = rubric_app::site_theme::parse_themes(&v);
    p.rows = (0..p.themes.len()).collect();
    p.current = Some("paper".into());
    p.at = Some(2);
    p.sample = Some("/posts/sample/".into());
    p.sample_shown = sample;
}

/// For `--snap`: the Theme Studio over the picker, at `stage`: `empty`, `brief` (words and one
/// reference of each kind), `problem` (the website failed), `drafting`, `review` (take 2 of 2)
/// or `failed`.
fn studio_scene(s: &mut State, stage: &str) {
    use rubric_app::studio::{Draft, Kind, Reference, Status, Take};
    theme_scene(s, true);
    s.drafter = Some("opus, low, tools".into());
    let st = &mut s.studio;
    st.open = true;
    if stage == "empty" {
        return;
    }
    st.words = rune::TextEdit::new("A gothic rulebook: crimson rules, black-letter headings, wide margins and small caps.");
    st.refs = vec![Reference::new(Kind::Url, "https://example.com/codex"), Reference::new(Kind::Pdf, "/home/x/rulebook.pdf"), Reference::new(Kind::Image, "/home/x/cover.png")];
    st.refs[1].pages = rune::TextEdit::new("1, 14, 22");
    if stage == "problem" {
        st.refs[0].problem = Some("Website needs Chromium".into());
        st.refs[0].fix = Some("Install Chromium".into());
    }
    let rgb = |h: &str| rubric_app::theme::Rgb::parse(h).unwrap().color();
    let take = |n: u32, name: &str, c: [&str; 6]| Take { n, name: name.into(), colors: c.map(rgb), fonts: "UnifrakturCook · EB Garamond · JetBrains Mono".into() };
    let draft = |status, takes: Vec<Take>, shown| Draft { status, phase: "Drafting theme".into(), started: rubric_app::draft::now_ms() - 42_000, message: None, takes, shown, problems: Vec::new(), components: Vec::new(), more: Vec::new(), editing: None };
    match stage {
        "drafting" => st.draft = Some(draft(Status::Drafting, Vec::new(), None)),
        "review" => {
            st.draft = Some(draft(Status::Ready, vec![
                take(1, "Gothic rulebook", ["#f3ecdc", "#1f1a14", "#9c1c1c", "#6b5f4f", "#d9ccb4", "#ebe1cc"]),
                take(2, "Gothic rulebook", ["#efe6d2", "#231c16", "#7d1420", "#665a4a", "#d2c4aa", "#e6dac2"]),
            ], Some(2)));
            st.name = rune::TextEdit::new("Gothic rulebook");
        }
        "components" | "note" | "more" => {
            use rubric_app::studio::{Component, PartStatus};
            let mut d = draft(Status::Ready, vec![take(1, "Gothic rulebook", ["#efe6d2", "#231c16", "#7d1420", "#665a4a", "#d2c4aa", "#e6dac2"])], Some(1));
            let note = |n: &str| Component { note: Some(n.into()), ..Component::default() };
            d.components = vec![
                ("header".into(), Component { accepted: true, ..Component::default() }),
                ("prose".into(), Component { accepted: true, ..Component::default() }),
                ("callout".into(), note("a thin crimson rule on the left, no fill")),
                ("table".into(), Component { status: Some(PartStatus::Rerolling), ..Component::default() }),
                ("code".into(), Component { status: Some(PartStatus::Failed), note: Some("darker ground".into()), message: Some("the harness could not run".into()), ..Component::default() }),
            ];
            d.more = ["banner", "divider", "pager", "posts", "steps", "tags", "timeline"].map(String::from).to_vec();
            st.draft = Some(d);
            st.name = rune::TextEdit::new("Gothic rulebook");
            match stage {
                "note" => st.open_part = Some("quote".into()),
                "more" => {
                    st.more_open = true;
                    st.open_part = Some("timeline".into());
                    st.part_note = rune::TextEdit::new("dates in small caps");
                }
                _ => {}
            }
        }
        "failed" => {
            let mut d = draft(Status::Failed, Vec::new(), None);
            d.message = Some("Theme not drafted".into());
            st.draft = Some(d);
        }
        _ => {}
    }
}

/// For `--snap`: the picker with a custom theme first, current and looked at.
fn custom_theme_scene(s: &mut State) {
    theme_scene(s, false);
    let mut v = serde_json::json!({ "name": "gothic-rulebook", "description": "A gothic rulebook: crimson rules, black-letter headings.", "palette": "gothic-rulebook", "custom": true,
        "colors": { "paper": "#efe6d2", "ink": "#231c16", "accent": "#7d1420" } });
    let mut list = rubric_app::site_theme::parse_themes(&serde_json::json!({ "themes": [v.take()] }));
    list.extend(std::mem::take(&mut s.site_theme.themes));
    s.site_theme.themes = list;
    s.site_theme.rows = (0..s.site_theme.themes.len()).collect();
    s.site_theme.current = Some("gothic-rulebook".into());
    s.site_theme.at = Some(0);
}

fn parts_scene(s: &mut State) {
    site_scene(s, false);
    s.drawer.open = false;
    s.left_cover = 0.0;
    let part = |name: &str, label: &str, kind: &str, place: &str, group: Option<&str>, of: Option<&str>, date: Option<&str>, words: Option<&str>| {
        let mut v = serde_json::json!({ "name": name, "label": label, "description": "", "kind": kind, "place": place, "writing": true, "changeable": true, "uses": { "blocks": 3, "pages": 2 } });
        if let Some(g) = group { v["group"] = g.into(); }
        if let Some(o) = of { v["of"] = o.into(); }
        if let Some(d) = date { v["date"] = d.into(); }
        if let Some(w) = words { v["words"] = w.into(); }
        v
    };
    let list = [
        part("recipe-card", "Recipe card", "own", "writing", None, None, Some("2026-11-28T10:00:00Z"), Some("a recipe with ingredients and steps, like a card")),
        part("recipe-card--compact", "Compact", "variant", "writing", None, Some("recipe-card"), Some("2026-11-29T10:00:00Z"), Some("smaller, for short recipes")),
        part("pantry-list", "Pantry list", "own", "writing", None, None, Some("2026-11-03T10:00:00Z"), Some("what is in the cupboard")),
        part("section", "Section", "catalog", "writing", Some("Writing"), None, None, None),
        part("lead", "Lead", "catalog", "writing", Some("Writing"), None, None, None),
        part("quote", "Quote", "catalog", "writing", Some("Writing"), None, None, None),
        part("callout", "Callout", "catalog", "writing", Some("Writing"), None, None, None),
        part("columns", "Columns", "catalog", "writing", Some("Layout"), None, None, None),
        part("fold", "Fold", "catalog", "writing", Some("Layout"), None, None, None),
        part("steps", "Steps", "catalog", "writing", Some("Lists and steps"), None, None, None),
        part("timeline", "Timeline", "catalog", "writing", Some("Lists and steps"), None, None, None),
        part("figure", "Figure", "catalog", "writing", Some("Media"), None, None, None),
        part("gallery", "Gallery", "catalog", "writing", Some("Media"), None, None, None),
    ];
    s.parts.all = list.iter().filter_map(rubric_app::parts::Entry::parse).collect();
    s.parts.open = true;
    s.parts.selected = Some("recipe-card".into());
}

/// For `--snap`: three problems in a post, the caret on the first one's word.
/// For `--snap`: a draft ready on its line, Tab's menu open with the settings it drafted, and
/// the bottom bar saying where it is: a `new:` line's, or a variant take of a placed part
/// (`part`).
fn ready_scene(s: &mut State, part: bool) {
    use rubric_app::draft::{self, Asked, Open, Status, View, What};
    s.site_failed = false;
    // Not the opened file: the server's notes on it never reach the scene.
    s.uri = "file:///scene/ticket.md".into();
    let line = if part { "::: ticket : worn and torn" } else { "::: new: a train ticket" };
    let text = format!("The path climbs behind the church.\n\n{line}\nPlatform 4.\n:::\n");
    s.edit = rune::TextEdit::new(&text);
    s.edit.set_caret("The path climbs behind the church.\n\n".len() + line.len());
    s.edit.focused = true;
    s.spans = state::spans(s);
    let wear = serde_json::json!({ "name": "wear", "type": "choice", "values": ["new", "used", "very-old"], "default": "new" });
    let fare = serde_json::json!({ "name": "fare", "type": "choice", "values": ["single", "return"], "default": "single" });
    let shift = 2;
    s.drafts = vec![(shift, Status::Ready { name: "ticket".into(), settings: vec!["fare".into(), "wear".into()] })];
    let mut view = View { words: if part { "worn and torn".into() } else { "a train ticket".into() }, status: Some("ready".into()), name: Some("ticket".into()), takes: 2, take: Some(2), ..View::default() };
    let part_view = part.then(|| rubric_app::part::Part::parse(&serde_json::json!({ "name": "ticket", "kind": "own", "settings": [fare, wear] })).unwrap());
    if part {
        view.of = Some("ticket".into());
        view.new_variant = Some("ticket".into());
    } else {
        view.settings = [fare, wear].iter().filter_map(rubric_app::part::Setting::parse).collect();
    }
    let open = Open { view: view.clone(), asked: Asked { line: shift, text: line.into(), what: What::Look }, take_before: None, tools: None, offer: None, offer_for: None, part: part_view.clone() };
    let panel = match &part_view {
        Some(_) => rubric_app::part::panel(s, &open),
        None => Some(rubric_app::panel::Panel::new(draft::MENU, "A train ticket", 250.0, draft::menu_rows(&view, None).0)),
    };
    s.view = Some(open);
    s.panels = panel.into_iter().collect();
}

fn problems_scene(s: &mut State) {
    s.site_failed = false;
    let body = "::: quote color=red size=huge\nWords on the page.\n:::\n\n::: callout kind=note\nThis block is never closed.\n";
    s.edit = rune::TextEdit::new(body);
    s.edit.set_caret(12);
    s.problems_len = s.edit.text.len();
    let uri = s.uri.clone();
    let shift = s.post.line_offset(&s.edit.text);
    let params = serde_json::json!({
        "uri": uri,
        "version": s.version,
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
            },
            {
                "range": { "start": { "line": shift + 4, "character": 0 }, "end": { "line": shift + 4, "character": 21 } },
                "severity": 2,
                "code": "unclosed-block",
                "source": "rubric",
                "message": "No closing :::",
                "data": { "fix": { "title": "Add :::", "range": { "start": { "line": shift + 5, "character": 27 }, "end": { "line": shift + 5, "character": 27 } }, "newText": "\n:::" } }
            }
        ]
    });
    if let Some(shifted) = rubric_app::post::incoming_notification_from_file("textDocument/publishDiagnostics", params, shift) {
        rubric_app::problems::update(s, &shifted);
    }
    s.spans = state::spans(s);
}

/// For `--snap`: a placed figure's menu with a variant too long for segments, and with its
/// values open when `open`.
fn cramped_scene(s: &mut State, open: bool) {
    use rubric_app::draft::{Asked, Open, View, What};
    s.site_failed = false;
    s.uri = "file:///scene/figure.md".into();
    let line = "::: figure variant=cat-patrol";
    let text = format!("The path climbs behind the church.\n\n{line}\n![A cat](cat.jpg)\n:::\n");
    s.edit = rune::TextEdit::new(&text);
    s.edit.set_caret("The path climbs behind the church.\n\n".len() + line.len());
    s.edit.focused = true;
    s.spans = state::spans(s);
    let choice = |name: &str, values: &[&str], value: Option<&str>| serde_json::json!({ "name": name, "type": "choice", "values": values, "default": values[0], "value": value });
    let part = rubric_app::part::Part::parse(&serde_json::json!({ "name": "figure", "kind": "variant", "variant": { "of": "figure", "name": "cat-patrol" },
        "settings": [
            choice("width", &["prose", "wide", "full"], None),
            choice("variant", &["plain", "cat-patrol", "kittens", "spotlight"], Some("cat-patrol")),
            choice("size", &["small", "medium", "large"], Some("medium")),
            choice("cats", &["few", "lots"], Some("lots")),
            choice("background", &["none", "soft"], None) ],
        "look": [
            choice("shadow", &["none", "soft", "deep"], None),
            choice("border", &["none", "outlined"], None),
            choice("corners", &["theme", "square", "round"], None),
            choice("text", &["normal", "smaller", "bigger"], None) ] })).unwrap();
    let view = View { words: "a figure".into(), of: Some("figure".into()), ..View::default() };
    let open_part = Open { view, asked: Asked { line: 2, text: line.into(), what: What::Look }, take_before: None, tools: None, offer: None, offer_for: None, part: Some(part.clone()) };
    s.panels = rubric_app::part::panel(s, &open_part).into_iter().collect();
    s.view = Some(open_part);
    if open {
        let p = rubric_app::part::choices(&part, "variant").unwrap();
        rubric_app::draft::second(s, p, "set:variant");
    }
}

/// For `--snap`: a placed figure's menu with its kept media and Alter image…, at `stage`:
/// "menu", "open" (the mode and words), "running" or "ready".
fn alter_scene(s: &mut State, stage: &str) {
    use rubric_app::draft::{Asked, Open, View, What};
    s.site_failed = false;
    s.uri = "file:///scene/figure.md".into();
    let line = "::: figure media=plate-garnished";
    let text = format!("Dinner was late, and worth it.\n\n{line}\n![A plate](/images/plate.jpg)\n:::\n");
    s.edit = rune::TextEdit::new(&text);
    s.edit.set_caret("Dinner was late, and worth it.\n\n".len() + line.len());
    s.edit.focused = true;
    s.spans = state::spans(s);
    let choice = |name: &str, values: &[&str], value: Option<&str>| serde_json::json!({ "name": name, "type": "choice", "values": values, "default": values[0], "value": value });
    let (status, takes, take) = match stage {
        "running" => ("running", 1, 1),
        "ready" => ("ready", 2, 2),
        _ => ("none", 0, 0),
    };
    let part = rubric_app::part::Part::parse(&serde_json::json!({ "name": "figure", "kind": "catalog",
        "settings": [
            choice("width", &["prose", "wide", "full"], None),
            choice("media", &["original", "plate-garnished", "emperor-flames"], Some("plate-garnished")) ],
        "look": [
            choice("shadow", &["none", "soft", "deep"], None),
            choice("corners", &["theme", "square", "round"], None) ],
        "alter": { "status": status, "photo": true, "takes": takes, "take": take, "of": "plate-garnished", "mode": "motion", "started": draft_now() - 14_000 } })).unwrap();
    let view = View { words: "a figure".into(), of: Some("figure".into()), ..View::default() };
    let open_part = Open { view, asked: Asked { line: 2, text: line.into(), what: What::Look }, take_before: None, tools: None, offer: None, offer_for: None, part: Some(part) };
    s.panels = rubric_app::part::panel(s, &open_part).into_iter().collect();
    s.view = Some(open_part);
    if stage == "running" {
        s.altering = vec![(2, draft_now() - 14_000)];
        s.draft_marks = rubric_app::draft::marks(s);
        s.now_ms = draft_now();
    }
    if stage == "open" {
        rubric_app::part::open_alter(s);
        s.field.text = "subtle steam rising from the plate".into();
        if let Some(p) = s.panels.get_mut(1) {
            for r in &mut p.rows {
                if let rubric_app::panel::Row::Field { value, .. } = r {
                    *value = "subtle steam rising from the plate".into();
                }
            }
        }
        rubric_app::look::sync_field(s);
        s.field_live = true;
        s.field.focused = true;
        s.edit.focused = false;
    }
}

fn draft_now() -> u64 {
    rubric_app::draft::now_ms()
}

/// For `--snap`: Change… open on a placed part's line, `words` typed in it.
fn prompt_scene(s: &mut State, words: &str) {
    ready_scene(s, true);
    rubric_app::part::open_change(s, Some(words.to_string()));
    rubric_app::look::sync_field(s);
    s.field_live = true;
    s.field.focused = true;
    s.edit.focused = false;
}

const KITTEN: &str = "a kitten that walks in from outside of the picture, running, stopping, yawning, different cat colors, speeds, actions, and the ability to make the picture different sizes";

/// For `--snap`: Vim keys on, the writing focused with the caret at `at`, then `keys` pressed.
fn vim_scene(s: &mut State, body: &str, at: usize, keys: &str) {
    s.site_failed = false;
    s.edit = rune::TextEdit::new(body);
    s.edit.set_caret(at);
    s.edit.focused = true;
    state::set_vim(s, true);
    for c in keys.chars() {
        s.vim.key(&mut s.edit, rubric_app::vim::Input::Char(c), 0);
    }
    s.harnesses_loaded = true;
    s.draft_marks = rubric_app::draft::marks(s);
    s.spans = state::spans(s);
}

/// For `--snap`: a post's details with its Leave out open, Comments left out.
fn leave_scene(s: &mut State) {
    rubric_scene(s, false);
    s.post = rubric_app::post::Post::Raw;
    s.rubric.open = false;
    if let Some(fm) = s.post.front_matter_mut() {
fm.set_hide(vec!["comments".into()]);
    }
    if let Some(mut first) = rubric_app::post::panel(s) {
first.focus("leave");
let mut leave = rubric_app::post::leave_panel(s);
leave.from = Some(first.active);
leave.focus("comments");
s.panels = vec![first, leave];
// Laid out as the window draws it, so the snap's first frame places the panels.
s.pane = [0.0, rubric_app::TITLE, 600.0, 730.0];
s.quiet_rect = [58.0, 120.0, 180.0, 24.0];
    }
}

/// The window's X11 id, copied out of the raw handle/// The window's X11 id, copied out of the raw handle (a plain number, safe to keep).
fn x11_id(window: &rune::WindowHandle) -> Option<u32> {
    use raw_window_handle::RawWindowHandle;
    window.with_raw_handle(|h| match h.as_raw() {
        RawWindowHandle::Xlib(x) => Some(x.window as u32),
        RawWindowHandle::Xcb(x) => Some(x.window.get()),
        _ => None,
    }).ok().flatten()
}

/// Whether the server is the stand-in, which never calls Jev: `--stub` among the app's
/// arguments, or `RUBRIC_STUB` set in its environment to anything but empty or `0`. The real
/// server otherwise. `--live`, the old way to the real one, is accepted and changes nothing.
fn stand_in(args: &[String], env: Option<&std::ffi::OsStr>) -> bool {
    args.iter().any(|a| a == "--stub") || env.is_some_and(|v| !v.is_empty() && v != "0")
}

/// The nearest folder above the file that holds `rubric.md`.
fn site_of(file: &Path) -> Option<PathBuf> {
    file.ancestors().skip(1).find(|d| d.join("rubric.md").is_file()).map(Path::to_path_buf)
}

/// Starts `site`'s server from a thread of its own. The site left behind is not stopped here: its
/// client said `rubric/leave` as it went, and its process stops only if no other editor is on it.
fn spawn_site_server(handle: rune::AppHandle<State>, repo: PathBuf, site: PathBuf, stub: bool, site_gen: u64) {
    std::thread::spawn(move || {
        let to_ui = handle.clone();
        let started = Client::start(&repo, &site, stub, move |m| to_ui.update_if(move |s, tx| {
            if s.site_gen != site_gen {
                return false;
            }
            let changed = state::incoming(s, m);
            state::follow_up(s, tx);
            changed
        }));
        match started {
            Ok(client) => handle.update(move |s, _| state::client_arrived(s, client, &site, site_gen)),
            Err(e) => {
                eprintln!("server: {e}");
                handle.update(move |s, _| {
                    state::site_not_started(s, site_gen);
                });
            }
        }
    });
}

/// SIGTERM, SIGINT and SIGHUP (`kill`, Ctrl+C in the terminal, the session ending) quit the app
/// as its close button does: the writing saves and the site's process hears the app leave. The
/// handler only writes a byte to a pipe; a thread of its own waits on it and asks the app to quit.
/// A second signal ends the app at once.
fn quit_on_signals(handle: rune::AppHandle<State>) {
    use std::sync::atomic::{AtomicI32, Ordering};
    static PIPE: AtomicI32 = AtomicI32::new(-1);
    extern "C" fn on_signal(_: libc::c_int) {
        let fd = PIPE.load(Ordering::Relaxed);
        if fd >= 0 {
            // SAFETY: write(2) is async-signal-safe; the byte is a constant. errno is kept for
            // the interrupted thread.
            unsafe {
                #[cfg(target_os = "linux")]
                let errno = libc::__errno_location();
                #[cfg(target_os = "macos")]
                let errno = libc::__error();
                let saved = *errno;
                libc::write(fd, [1u8].as_ptr().cast(), 1);
                *errno = saved;
            }
        }
    }
    let mut fds = [0 as libc::c_int; 2];
    // SAFETY: plain libc calls on a pipe this function owns, before any signal can use it.
    unsafe {
        if libc::pipe(fds.as_mut_ptr()) != 0 {
            return;
        }
        for fd in fds {
            libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC);
        }
        // A full pipe never blocks the handler.
        libc::fcntl(fds[1], libc::F_SETFL, libc::fcntl(fds[1], libc::F_GETFL) | libc::O_NONBLOCK);
        PIPE.store(fds[1], Ordering::Relaxed);
        let mut act: libc::sigaction = std::mem::zeroed();
        act.sa_sigaction = on_signal as extern "C" fn(libc::c_int) as libc::sighandler_t;
        // The handler is reset by its first signal, so a second one ends the app.
        act.sa_flags = libc::SA_RESTART | libc::SA_RESETHAND;
        libc::sigemptyset(&mut act.sa_mask);
        for sig in [libc::SIGTERM, libc::SIGINT, libc::SIGHUP] {
            libc::sigaction(sig, &act, std::ptr::null_mut());
        }
    }
    let read = fds[0];
    let _ = std::thread::Builder::new().name("signals".into()).spawn(move || {
        let mut b = [0u8; 1];
        // SAFETY: a blocking read of one byte from the pipe's read end, owned by this thread.
        let n = unsafe { libc::read(read, b.as_mut_ptr().cast(), 1) };
        if n == 1 {
            handle.quit();
        }
    });
}

fn main() {
    let begun = std::time::Instant::now();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let stub = stand_in(&args, std::env::var_os("RUBRIC_STUB").as_deref());
    x11_session();

    let mut known_sites = rubric_app::sites::load_list(None);
    let (target, site) = match args.iter().find(|a| !a.starts_with("--")) {
        Some(arg) => {
            let path = match std::fs::canonicalize(arg) {
                Ok(p) => p,
                Err(e) => {
                    eprintln!("{arg}: {e}");
                    std::process::exit(1);
                }
            };
            if path.is_dir() {
                if !path.join("rubric.md").is_file() {
                    eprintln!("{}: not a Rubric site (no rubric.md)", path.display());
                    std::process::exit(1);
                }
                (Target::Folder(path.clone()), Some(path))
            } else {
                let text = match std::fs::read_to_string(&path) {
                    Ok(t) => t,
                    Err(e) => {
                        eprintln!("{}: {e}", path.display());
                        std::process::exit(1);
                    }
                };
                let site = site_of(&path);
                (Target::File(path, text), site)
            }
        }
        None => match rubric_app::sites::startup_site(&known_sites) {
            Some(last) => (Target::Folder(last.clone()), Some(last)),
            None => (Target::Sites(known_sites.clone()), None),
        },
    };
    if let Some(s_dir) = &site {
        let name = rubric_app::sites::read_site_name(s_dir);
        rubric_app::sites::upsert_site(&mut known_sites, s_dir.clone(), name, rubric_app::sites::now_secs());
        let _ = rubric_app::sites::save_list(None, &known_sites);
    }
    let _ = OPENED.set(target);

    let mut app = App::new(AppSpec::<State> {
        fonts: rubric_app::fonts::FONTS,
        families: rubric_app::fonts::FAMILIES,
        // For `--snap out.png --scene <name>` in a debug build: drawn headless.
        scenes: &[
            ("themes", rubric_app::look::show_themes),
            ("publish-published", |s: &mut State| {
                s.publish.at = Some("2026-12-01T10:00:00Z".into());
                s.publish.published_now = true;
            }),
            ("key-sheet", |s: &mut State| {
                s.jev_key_source = Some("none".into());
                s.jev_key_sheet = Some(state::KeySheet {
                    edit: rune::TextEdit::new(""),
                    revealed: false,
                    checking: false,
                    pending: None,
                    error: None,
                });
            }),
            ("key-sheet-refused", |s: &mut State| {
                s.jev_key_source = Some("none".into());
                s.jev_key_sheet = Some(state::KeySheet {
                    edit: rune::TextEdit::new("ts_invalid_example_key"),
                    revealed: false,
                    checking: false,
                    pending: None,
                    error: Some("Key refused".into()),
                });
            }),
            ("status-no-key", |s: &mut State| {
                s.jev_key_source = Some("none".into());
                s.jev_key_later = true;
            }),
            ("status-refused", |s: &mut State| {
                s.jev_refused = true;
            }),
            ("status-no-tool", |s: &mut State| {
                s.edit = rune::TextEdit::new("::: new: a tide clock\n:::\n");
                s.edit.set_caret(10);
                s.harnesses_loaded = true;
                for t in &mut s.settings_tools {
                    t.installed = false;
                }
                s.draft_marks = rubric_app::draft::marks(s);
                s.spans = state::spans(s);
            }),
            ("site-drawer", |s: &mut State| site_scene(s, false)),
            ("site-drawer-tag", |s: &mut State| site_scene(s, true)),
            ("tag-menu", |s: &mut State| {
                site_scene(s, false);
                s.drawer.tags_open = true;
                s.drawer.menu = Some(rubric_app::drawer::PostMenu { uri: "tag:cooking".into(), title: "Cooking".into(), draft: false, row_rect: [8.0, 260.0, rubric_app::drawer::MENU_WIDTH, 30.0] });
                s.panels = vec![rubric_app::drawer::tag_menu_panel()];
            }),
            ("starter", |s: &mut State| {
                s.site_failed = false;
                s.post = rubric_app::post::Post::Raw;
                s.edit = rune::TextEdit::new("Three things went wrong with the rice.\n\n::: steps\n:::\n\nAnd then it was fine.\n");
                s.edit.set_caret("Three things went wrong with the rice.\n\n::: steps".len());
                s.edit.focused = true;
                s.starters = vec![rubric_app::starters::Starter {
                    line: 2,
                    close: 3,
                    opener: "::: steps".into(),
                    part: "steps".into(),
                    body: vec!["### The first step".into(), "".into(), "What to do, in a sentence or two.".into()],
                }];
                s.spans = state::spans(s);
            }),
            ("rubric-text", |s: &mut State| rubric_scene(s, false)),
            ("rubric-list", |s: &mut State| rubric_scene(s, true)),
            ("rubric-scope", |s: &mut State| {
                rubric_scene(s, true);
                s.rubric.rects.insert("scope-banner".into(), [120.0, 250.0, 40.0, 16.0]);
                let p = s.rubric.frame.as_ref().and_then(|f| f.part("banner")).cloned().unwrap_or_default();
                s.panels = vec![rubric_app::panel::Panel::new(rubric_app::rubric::SCOPE, p.label.clone(), rubric_app::rubric::SCOPE_WIDTH, rubric_app::rubric::scope_rows(&p.scope, &p.scope_allowed))];
                s.rubric.menu = Some("banner".into());
            }),
            ("parts", parts_scene),
            ("parts-new", |s: &mut State| {
                parts_scene(s);
                s.parts.field = rune::TextEdit::new("a ladle with steam");
                s.parts.ranked = Some(("a ladle with steam".into(), Vec::new()));
                s.parts.selected = Some(rubric_app::parts::NEW_ROW.into());
            }),
            ("parts-search", |s: &mut State| {
                parts_scene(s);
                s.parts.field = rune::TextEdit::new("cupboard");
                s.parts.selected = Some("pantry-list".into());
            }),
            ("parts-menu", |s: &mut State| {
                parts_scene(s);
                s.parts.menu = Some("recipe-card".into());
                s.parts.more_rects.insert("recipe-card".into(), [452.0, 88.0, 26.0, 24.0]);
                s.panels = vec![rubric_app::panel::Panel::new(rubric_app::parts::MENU, "Recipe card", rubric_app::parts::MENU_WIDTH, vec![
                    rubric_app::panel::Row::Item(rubric_app::panel::Item::new("change", "Change…")),
                    rubric_app::panel::Row::Sep,
                    rubric_app::panel::Row::Item(rubric_app::panel::Item::new("remove", "Remove…").danger().more()),
                ])];
            }),
            ("parts-remove", |s: &mut State| {
                parts_scene(s);
                s.parts.menu = Some("recipe-card".into());
                s.parts.more_rects.insert("recipe-card".into(), [452.0, 88.0, 26.0, 24.0]);
                let mut p = rubric_app::panel::Panel::new(rubric_app::parts::CONFIRM, "Recipe card", rubric_app::parts::MENU_WIDTH, vec![
                    rubric_app::panel::Row::Title("3 blocks on 2 pages".into()),
                    rubric_app::panel::Row::Item(rubric_app::panel::Item::new("remove", "Remove").danger()),
                    rubric_app::panel::Row::Item(rubric_app::panel::Item::new("keep", "Keep")),
                ]);
                p.focus("keep");
                s.panels = vec![p];
            }),
            ("site-theme", |s: &mut State| theme_scene(s, false)),
            ("site-theme-sample", |s: &mut State| theme_scene(s, true)),
            ("site-theme-custom", custom_theme_scene),
            ("studio-empty", |s: &mut State| studio_scene(s, "empty")),
            ("studio-brief", |s: &mut State| studio_scene(s, "brief")),
            ("studio-brief-problem", |s: &mut State| studio_scene(s, "problem")),
            ("studio-drafting", |s: &mut State| studio_scene(s, "drafting")),
            ("studio-review", |s: &mut State| studio_scene(s, "review")),
            ("studio-failed", |s: &mut State| studio_scene(s, "failed")),
            ("studio-review-components", |s: &mut State| studio_scene(s, "components")),
            ("studio-note", |s: &mut State| studio_scene(s, "note")),
            ("studio-more-parts", |s: &mut State| studio_scene(s, "more")),
            ("site-theme-menu", |s: &mut State| {
                custom_theme_scene(s);
                // The current theme is the catalog's: Remove… is on.
                s.site_theme.current = Some("paper".into());
                let mut tx = rune::Tx::default();
                rubric_app::site_theme::open_menu(s, "gothic-rulebook", &mut tx);
                // Where the row's `···` is laid out in the column; the window's own layout
                // replaces it from the next frame.
                s.site_theme.more_rects.insert("gothic-rulebook".into(), [238.0, rubric_app::TITLE + 106.0, 28.0, 28.0]);
            }),
            ("view", |s: &mut State| {
                s.site_failed = false;
                s.panels = vec![rubric_app::toolbar::view_panel(s)];
                rubric_app::toolbar::sync_cover(s);
            }),
            ("view-zoomed", |s: &mut State| {
                s.site_failed = false;
                s.writing_zoom = 125;
                s.page_zoom = rubric_app::toolbar::PageZoom::Fit;
                s.page_width = rubric_app::toolbar::PageWidth::Phone;
                s.spans = state::spans(s);
                s.panels = vec![rubric_app::toolbar::view_panel(s)];
                rubric_app::toolbar::sync_cover(s);
            }),
            ("band-draft", |s: &mut State| {
                s.site_failed = false;
                if let Some(fm) = s.post.front_matter_mut() {
                    fm.set_draft(true);
                }
            }),
            ("band-sample", |s: &mut State| {
                parts_scene(s);
                s.parts.shown = Some("recipe-card".into());
            }),
            ("post-leave", leave_scene),
            ("rubric-links", |s: &mut State| {
                rubric_scene(s, true);
                s.rubric.links_from = Some(rubric_app::rubric::View::List);
            }),
            ("rubric-address", |s: &mut State| {
                rubric_scene(s, true);
                s.rubric.links_from = Some(rubric_app::rubric::View::List);
                s.rubric.address = Some(rubric_app::rubric::Address {
                    name: rune::TextEdit::new("Instagram"),
                    url: rune::TextEdit::new("instagram.com/firstkitchen"),
                });
            }),
            ("block", |s: &mut State| {
                s.site_failed = false;
                let text = "::: theme paper\n\n::: banner\nChristmas menus are up: three dinners under ten pounds.\n:::\n";
                if let Some((b, body)) = rubric_app::post::split_block(text, "banner", "Banner", 2, 4) {
                    s.post = rubric_app::post::Post::Block(b);
                    s.edit = rune::TextEdit::new(body);
                    s.title = "Banner".into();
                    s.spans = state::spans(s);
                }
            }),
            ("hugo-error", |s: &mut State| {
                s.page_problem = Some("Hugo 0.169.0 not downloaded: offline".into());
            }),
            ("problems", problems_scene),
            ("draft-ready", |s: &mut State| ready_scene(s, false)),
            ("part-ready", |s: &mut State| ready_scene(s, true)),
            ("part-cramped", |s: &mut State| cramped_scene(s, false)),
            ("part-cramped-choices", |s: &mut State| cramped_scene(s, true)),
            ("alter-menu", |s: &mut State| alter_scene(s, "menu")),
            ("alter-open", |s: &mut State| alter_scene(s, "open")),
            ("alter-running", |s: &mut State| alter_scene(s, "running")),
            ("alter-ready", |s: &mut State| alter_scene(s, "ready")),
            ("prompt-empty", |s: &mut State| prompt_scene(s, "")),
            ("prompt-grown", |s: &mut State| prompt_scene(s, KITTEN)),
            ("prompt-capped", |s: &mut State| prompt_scene(s, &[KITTEN; 3].join(" "))),
            // Sitting 4: Vim keys (the board `Inline-Problem`'s block caret and `Normal`).
            ("vim-normal", |s: &mut State| vim_scene(s, "The path climbs behind the church.\n\nWords on the page.\n", "The path climbs b".len(), "")),
            ("vim-normal-end", |s: &mut State| vim_scene(s, "The path climbs behind the church.\n\nWords on the page.\n", "The path climbs behind the church.\n".len(), "")),
            ("vim-normal-200", |s: &mut State| {
                vim_scene(s, "The path climbs behind the church.\n\n世界 and words.\n", "The path climbs behind the church.\n\n".len(), "");
                // As a saved zoom is at start.
                s.writing_zoom = 200;
                s.writing_zoom_synced = 200;
                s.spans = state::spans(s);
            }),
            ("vim-normal-new", |s: &mut State| vim_scene(s, "The path climbs behind the church.\n\n::: new: a tide clock\n:::\n", "The path climbs behind the church.\n\n::: n".len(), "")),
            ("vim-visual", |s: &mut State| vim_scene(s, "The path climbs behind the church.\n\nWords on the page.\n", "The path ".len(), "vee")),
            // The Vim shelf: each mode's word, and the command typed so far.
            ("vim-insert", |s: &mut State| vim_scene(s, "The path climbs behind the church.\n\nWords on the page.\n", "The path ".len(), "i")),
            ("vim-visual-line", |s: &mut State| vim_scene(s, "The path climbs behind the church.\n\nWords on the page.\n", "The path ".len(), "Vj")),
            ("vim-pending", |s: &mut State| vim_scene(s, "The path climbs behind the church.\n\nWords on the page.\n", "The path ".len(), "ys")),
            // Sitting 3 of the interface pass: the boards `Inline-Problem`, `Inline-Complete`
            // and `Inline-Draft`.
            ("inline-problem", |s: &mut State| {
                problems_scene(s);
                s.edit.focused = true;
                rubric_app::inline::changed(s);
            }),
            ("inline-spell", |s: &mut State| {
                s.site_failed = false;
                let body = "The path climbs behind the church.\n\nWe never recieve letters from the valley now.\n";
                s.edit = rune::TextEdit::new(body);
                s.edit.set_caret(body.find("recieve").unwrap_or(0) + 3);
                s.edit.focused = true;
                s.last_range = s.edit.range();
                rubric_app::spell::check_now(s);
                rubric_app::spell::suggest_now(s);
            }),
            ("inline-picks", |s: &mut State| {
                use rubric_app::ghost::{Ghost, Pick, Pin};
                s.site_failed = false;
                let line = "::: a warning about the tide";
                let body = format!("The path climbs behind the church.\n\n{line}\nThe causeway floods by four.\n:::\n");
                s.edit = rune::TextEdit::new(&body);
                s.edit.set_caret("The path climbs behind the church.\n\n".len() + line.len());
                s.edit.focused = true;
                s.last_range = s.edit.range();
                s.spans = state::spans(s);
                let pick = |plain: &str| Pick { show: format!(" → {plain}"), at: (2, line.len() as u32), pin: Some(Pin { line: 2, text: format!("::: {plain}"), acts: true, build: false, change: false, drop: None }) };
                let picks = vec![pick("callout kind=warning"), pick("note"), pick("quote")];
                s.ghost = Some(Ghost { line: 2, version: s.version, picks, at: 1, chose: true });
                rubric_app::inline::changed(s);
            }),
            ("inline-complete", |s: &mut State| {
                s.site_failed = false;
                s.edit = rune::TextEdit::new("The path climbs behind the church.\n\n::: quote size=large \nNot all those who wander are lost.\n:::\n");
                s.edit.set_caret("The path climbs behind the church.\n\n::: quote size=large ".len());
                s.edit.focused = true;
                s.spans = state::spans(s);
                let part = serde_json::json!({ "name": "quote", "kind": "catalog", "settings": [
                    { "name": "size", "type": "choice", "values": ["normal", "large"], "default": "normal" },
                    { "name": "align", "type": "choice", "values": ["left", "center"], "default": "left" },
                    { "name": "cite", "type": "text" }
                ], "look": [
                    { "name": "shadow", "type": "choice", "values": ["none", "soft", "deep"], "default": "none" },
                    { "name": "border", "type": "choice", "values": ["none", "thin", "thick"], "default": "none" },
                    { "name": "corners", "type": "choice", "values": ["theme", "square", "round"], "default": "theme" },
                    { "name": "text", "type": "choice", "values": ["normal", "small", "large"], "default": "normal" }
                ] });
                if let Some(part) = rubric_app::part::Part::parse(&part) {
                    rubric_app::inline::show_values(s, part, "align");
                }
            }),
            ("inline-draft", |s: &mut State| {
                use rubric_app::draft::Status;
                s.site_failed = false;
                let body = "::: new: a recipe card\n### Bread\n:::\n\n::: new: a map of the walk\nFrom the church to the water.\n:::\n\n::: new: three photos in a row\n![Gate](gate.jpg)\n:::\n\n::: new: a weather box\nRain by four.\n:::\n";
                s.edit = rune::TextEdit::new(body);
                s.edit.set_caret(body.find("three photos").unwrap_or(0));
                s.edit.focused = true;
                s.harnesses_loaded = true;
                s.now_ms = rubric_app::draft::now_ms();
                s.drafts = vec![
                    (4, Status::Drafting { started_ms: s.now_ms.saturating_sub(42_000), shown: None }),
                    (8, Status::Ready { name: "photo-row".into(), settings: Vec::new() }),
                    (12, Status::Failed { message: Some("timed out".into()) }),
                ];
                s.draft_marks = rubric_app::draft::marks(s);
                s.spans = state::spans(s);
            }),
        ],
        // Insert part…'s list pause and autosave deadline.
        poll: Some(rubric_app::state::poll),
        // Window-wide shortcuts and panel keys when the writing pane is hidden (page-only view).
        on_key: Some(rubric_app::editor::window_key),
        // The waker Chromium's page surfaces use when a frame arrives.
        setup: Some(rubric_app::chromium::set_waker::<State>),
        ..AppSpec::new("Rubric", SIZE, init, rubric_app::view)
    });
    // The input method's composition for Chromium's page.
    app = app.on_ime(rubric_app::page_ime);
    // On Linux, no system frame: the toolbar row moves the window and the edges resize it.
    #[cfg(target_os = "linux")]
    {
        let mut opts = rune::WindowOptions::default();
        opts.borderless = true;
        app = app.window_options(opts);
    }

    // The main window, once made, for placing Settings over it.
    let main_window = std::sync::Arc::new(std::sync::Mutex::new(None::<rune::WindowHandle>));

    // Settings secondary window (Ctrl+,): starts windowless (zero startup cost), takes keys
    // independently, closes by hiding without quitting the app, and exits with the main window.
    let settings_app = App::new(AppSpec::<rubric_app::settings::SettingsState> {
        fonts: rubric_app::fonts::FONTS,
        families: rubric_app::fonts::FAMILIES,
        on_key: Some(rubric_app::settings::key),
        scenes: rubric_app::settings::SCENES,
        ..AppSpec::new(
            "Settings",
            (rubric_app::settings::WINDOW_WIDTH, rubric_app::settings::WINDOW_HEIGHT),
            rubric_app::settings::SettingsState::default,
            rubric_app::settings::view,
        )
    })
    .windowless()
    .on_close(|s, _| s.on_closed());
    // One size for every state, the minimum and the maximum the same: a tiling desktop floats a
    // window that cannot change size. It opens centered over the main window (`on_open_settings`).
    let settings_size = (rubric_app::settings::WINDOW_WIDTH, rubric_app::settings::WINDOW_HEIGHT);
    let mut settings_opts = rune::WindowOptions::default();
    settings_opts.borderless = cfg!(target_os = "linux");
    settings_opts.resizable = false;
    settings_opts.visible = false;
    settings_opts.min_size = Some(settings_size);
    settings_opts.max_size = Some(settings_size);
    let (settings_handle, settings_win) = app.window(
        rune::WindowSpec::from_app("settings", settings_app).options(settings_opts),
    );

    // Wire bidirectional handles between the main window and the Settings window.
    {
        let open_h = settings_handle.clone();
        let sync_h = settings_handle.clone();
        let main_win = main_window.clone();
        let settings_win = settings_win.clone();
        app.handle().update(move |s, _| {
            let oh = open_h.clone();
            let main_win = main_win.clone();
            let settings_win = settings_win.clone();
            s.on_open_settings = Some(Box::new(move |s: &State| {
                let snap = state::settings_snapshot(s);
                oh.update(move |st, tx| { st.apply_snapshot(snap, tx); st.reveal_model(tx); });
                if let Some(pl) = main_win.lock().ok().and_then(|w| w.as_ref().and_then(rune::WindowHandle::placement)) {
                    settings_win.set_position(rubric_app::settings::centered_over(pl.content_position, pl.content_size, pl.scale));
                }
                oh.open();
            }));
            let ch = sync_h.clone();
            s.on_close_settings = Some(Box::new(move || {
                ch.update(|st, tx| {
                    st.on_closed();
                    tx.close_window();
                });
            }));
            let sh = sync_h.clone();
            s.on_sync_settings = Some(Box::new(move |s: &State| {
                if sh.is_visible() {
                    let snap = state::settings_snapshot(s);
                    sh.update_if(move |st, tx| st.apply_snapshot(snap, tx));
                }
            }));
            let kh = sync_h.clone();
            s.on_settings_key_check = Some(Box::new(move |res| {
                kh.update(move |st, tx| {
                    rubric_app::settings::apply_key_check(st, res, tx);
                });
            }));
        });
        let main_h = app.handle();
        settings_handle.update(move |st, _| {
            let h1 = main_h.clone();
            st.on_theme = Some(Box::new(move |choice| {
                h1.update(move |s, tx| {
                    tx.color_motion(rune::Spring::NONE);
                    state::apply_theme_choice(s, choice);
                });
            }));
            let h2 = main_h.clone();
            st.on_markdown = Some(Box::new(move |mode| {
                h2.update(move |s, tx| {
                    tx.color_motion(rune::Spring::NONE);
                    state::set_markdown_mode(s, mode);
                });
            }));
            let hv = main_h.clone();
            st.on_vim = Some(Box::new(move |on| {
                hv.update(move |s, _| state::set_vim(s, on));
            }));
            let hs = main_h.clone();
            st.on_spellcheck = Some(Box::new(move |on| {
                hs.update(move |s, _| state::set_spellcheck(s, on));
            }));
            let he = main_h.clone();
            st.on_edit_vimrc = Some(Box::new(move || {
                he.update(|s, tx| {
                    state::open_vimrc(s, tx);
                });
            }));
            let h3 = main_h.clone();
            st.on_drafter_query = Some(Box::new(move |harness, model| {
                h3.update_if(move |s, _| {
                    state::query_settings_drafter(s, harness, model);
                    false
                });
            }));
            let h8 = main_h.clone();
            st.on_tool_models = Some(Box::new(move |tool| {
                h8.update_if(move |s, _| {
                    state::load_tool_models(s, tool);
                    false
                });
            }));
            let h4 = main_h.clone();
            st.on_set_drafter = Some(Box::new(move |harness, model, effort| {
                h4.update_if(move |s, _| {
                    state::apply_settings_drafter(s, harness, model, effort);
                    false
                });
            }));
            let h6 = main_h.clone();
            st.on_key_changed = Some(Box::new(move || {
                h6.update(move |s, _| {
                    state::jev_key_changed(s);
                });
            }));
            let h9 = main_h.clone();
            st.on_check_key = Some(Box::new(move |key| {
                h9.update_if(move |s, _| {
                    state::check_settings_key(s, key);
                    false
                });
            }));
            let h7 = main_h.clone();
            st.on_hidden = Some(Box::new(move || {
                h7.update_if(|s, _| std::mem::replace(&mut s.settings_open, false));
            }));
            let h5 = main_h.clone();
            st.on_new_sites_in = Some(Box::new(move |dir| {
                h5.update_if(move |s, _| {
                    s.sites.default_parent = dir;
                    false
                });
            }));
        });
    }

    // Publish, a window of its own as Settings is: centered over the main window, one size, and
    // closed by a press in the main window.
    let publish_app = App::new(AppSpec::<rubric_app::publish::PublishWindow> {
        fonts: rubric_app::fonts::FONTS,
        families: rubric_app::fonts::FAMILIES,
        on_key: Some(rubric_app::publish::key),
        poll: Some(rubric_app::publish::poll),
        scenes: rubric_app::publish::SCENES,
        ..AppSpec::new(
            "Publish",
            (rubric_app::publish::WINDOW_WIDTH, rubric_app::publish::WINDOW_HEIGHT),
            rubric_app::publish::PublishWindow::default,
            rubric_app::publish::view,
        )
    })
    .windowless()
    .on_close(|w, _| w.on_closed());
    let publish_size = (rubric_app::publish::WINDOW_WIDTH, rubric_app::publish::WINDOW_HEIGHT);
    let mut publish_opts = rune::WindowOptions::default();
    publish_opts.borderless = cfg!(target_os = "linux");
    publish_opts.resizable = false;
    publish_opts.visible = false;
    publish_opts.min_size = Some(publish_size);
    publish_opts.max_size = Some(publish_size);
    let (publish_handle, publish_win) = app.window(rune::WindowSpec::from_app("publish", publish_app).options(publish_opts));
    {
        let open_h = publish_handle.clone();
        let close_h = publish_handle.clone();
        let sync_h = publish_handle.clone();
        let main_win = main_window.clone();
        app.handle().update(move |s, _| {
            let oh = open_h.clone();
            let main_win = main_win.clone();
            let publish_win = publish_win.clone();
            s.publish.on_open = Some(Box::new(move |s: &State| {
                let snap = rubric_app::publish::snapshot(s);
                oh.update(move |w, _| w.apply(snap));
                if let Some(pl) = main_win.lock().ok().and_then(|w| w.as_ref().and_then(rune::WindowHandle::placement)) {
                    publish_win.set_position(rubric_app::publish::centered_over(pl.content_position, pl.content_size, pl.scale));
                }
                oh.open();
            }));
            let ch = close_h.clone();
            s.publish.on_close = Some(Box::new(move || {
                ch.update(|w, tx| {
                    w.on_closed();
                    tx.close_window();
                });
            }));
            let sh = sync_h.clone();
            s.publish.on_sync = Some(Box::new(move |s: &State| {
                if sh.is_visible() {
                    let snap = rubric_app::publish::snapshot(s);
                    sh.update(move |w, _| w.apply(snap));
                }
            }));
        });
        let main_h = app.handle();
        publish_handle.update(move |w, _| {
            let h1 = main_h.clone();
            w.to_main = Some(Box::new(move |ask| {
                h1.update(move |s, tx| rubric_app::publish::asked(s, ask, tx));
            }));
            let h2 = main_h.clone();
            w.on_hidden = Some(Box::new(move || {
                h2.update_if(|s, _| std::mem::replace(&mut s.publish.open, false));
            }));
        });
    }

    // Site settings, a window of its own as Publish is.
    let site_app = App::new(AppSpec::<rubric_app::site_window::SiteWindow> {
        fonts: rubric_app::fonts::FONTS,
        families: rubric_app::fonts::FAMILIES,
        on_key: Some(rubric_app::site_window::key),
        scenes: rubric_app::site_window::SCENES,
        ..AppSpec::new(
            "Site settings",
            (rubric_app::site_window::WINDOW_WIDTH, rubric_app::site_window::WINDOW_HEIGHT),
            rubric_app::site_window::SiteWindow::default,
            rubric_app::site_window::view,
        )
    })
    .windowless()
    .on_close(|w, _| w.on_closed());
    let site_size = (rubric_app::site_window::WINDOW_WIDTH, rubric_app::site_window::WINDOW_HEIGHT);
    let mut site_opts = rune::WindowOptions::default();
    site_opts.borderless = cfg!(target_os = "linux");
    site_opts.resizable = false;
    site_opts.visible = false;
    site_opts.min_size = Some(site_size);
    site_opts.max_size = Some(site_size);
    let (site_handle, site_win) = app.window(rune::WindowSpec::from_app("site", site_app).options(site_opts));
    {
        let open_h = site_handle.clone();
        let close_h = site_handle.clone();
        let sync_h = site_handle.clone();
        let main_win = main_window.clone();
        app.handle().update(move |s, _| {
            let oh = open_h.clone();
            let main_win = main_win.clone();
            let site_win = site_win.clone();
            s.site_settings.on_open = Some(Box::new(move |s: &State| {
                let snap = rubric_app::settings::site_snapshot(s, true);
                oh.update(move |w, tx| w.apply(snap, tx));
                if let Some(pl) = main_win.lock().ok().and_then(|w| w.as_ref().and_then(rune::WindowHandle::placement)) {
                    site_win.set_position(rubric_app::site_window::centered_over(pl.content_position, pl.content_size, pl.scale));
                }
                oh.open();
            }));
            let ch = close_h.clone();
            s.site_settings.on_close = Some(Box::new(move || {
                ch.update(|w, tx| {
                    w.on_closed();
                    tx.close_window();
                });
            }));
            let sh = sync_h.clone();
            s.site_settings.on_sync = Some(Box::new(move |s: &State| {
                if sh.is_visible() {
                    let snap = rubric_app::settings::site_snapshot(s, false);
                    sh.update(move |w, tx| w.apply(snap, tx));
                }
            }));
        });
        let main_h = app.handle();
        site_handle.update(move |w, _| {
            let h1 = main_h.clone();
            w.to_main = Some(Box::new(move |ask| {
                h1.update(move |s, tx| rubric_app::settings::site_asked(s, ask, tx));
            }));
            let h2 = main_h.clone();
            w.on_hidden = Some(Box::new(move || {
                h2.update_if(|s, _| std::mem::replace(&mut s.site_settings.open, false));
            }));
        });
    }

    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).parent().expect("app/ is in the repo").to_path_buf();
    // Wire site switching (and Retry): starts the new site's server.
    {
        let switch_handle = app.handle();
        let switch_repo = repo.clone();
        app.handle().update(move |s, _| {
            let h = switch_handle.clone();
            let r = switch_repo.clone();
            s.on_switch_site = Some(Box::new(move |_old_site, new_site, site_gen| {
                spawn_site_server(h.clone(), r.clone(), new_site, stub, site_gen);
            }));
        });
    }

    quit_on_signals(app.handle());

    // The server, from a thread of its own, so the first frame never waits on it.
    match site {
        Some(site) => {
            spawn_site_server(app.handle(), repo, site, stub, 0);
        }
        None => {}
    }

    // The seconds of "drafting 12 s" and the end of a flash: a thread that wakes the app once
    // a second while either shows, and is parked the rest of the time.
    let ticks = app.handle();
    let on = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let running = on.clone();
    let ticker = std::thread::spawn(move || loop {
        if !running.load(std::sync::atomic::Ordering::Relaxed) {
            std::thread::park();
            continue;
        }
        std::thread::sleep(std::time::Duration::from_secs(1));
        ticks.update_if(|s, _| rubric_app::draft::tick(s));
    });
    let thread = ticker.thread().clone();
    app.handle().update(move |s, _| s.ticker = Some(state::Ticker { on, thread }));

    // A caret moved by keys or the pointer is no edit, and nothing reports it. `AppSpec::poll`
    // runs at the start of a frame, before its input, so a move was seen a frame late, and never
    // when the app then rested. After each drawn frame instead: a move goes to the state.
    // Set after each frame while something is open over the window: the page's presses close it.
    let covered_flag = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let page_covered = covered_flag.clone();
    let moves = app.handle();
    let handle = app.handle();
    // Spellcheck's worker starts once the first frame is drawn, and answers into the state.
    let spell_handle = app.handle();
    let mut spell_started = false;
    app.on_frame_drawn(move |rt| {
        if !spell_started {
            spell_started = true;
            let h = spell_handle.clone();
            let reply: rubric_app::spell::Replies = std::sync::Arc::new(move |r| h.update_if(move |s, _| rubric_app::spell::reply(s, r)));
            spell_handle.update_if(move |s, _| {
                s.spell.reply = Some(reply);
                rubric_app::spell::start(s);
                false
            });
        }
        // During a view switch or page-only drawer/popover slide, follow Rune's presented `"page"`
        // rect with position-only moves, resizing once at rest when shrinking.
        if let Some(slide) = rt.state.view_slide.get()
            && let Some((rect, _)) = rt.presented("page")
        {
            let held = slide.holds_under();
            state::page_presented(&rt.state, rect, rt.window_scale());
            if held && rt.state.view_slide.get().is_none() {
                moves.update(|_, tx| tx.instant());
            }
        }
        // Tab to the menu on screen, and Return on a drawer row to post drawn, for the findings.
        if let Some(said) = state::menu_drawn(&rt.state) {
            eprintln!("{said}");
        }
        if let Some(said) = state::switch_drawn(&rt.state) {
            eprintln!("{said}");
        }
        if rubric_app::trace::on() {
            rubric_app::trace::frame(|| {
                let s = &rt.state;
                let focused: Vec<String> = rt.elements().into_iter().filter(|e| e.focused).map(|e| e.key.clone().unwrap_or_else(|| "?".into())).collect();
                let panels: Vec<String> = s.panels.iter().map(|p| format!("{}@{}", p.id, p.active_id().unwrap_or("-"))).collect();
                format!("focused {focused:?} ime_area {:?} panels {panels:?} field_live {} held {} edit.focused {} field.focused {} picker {:?}",
                    rt.ime_area.map(|a| a.map(|v| v.round())), s.field_live, s.held.is_some(), s.edit.focused, s.field.focused, s.site_theme.open.then_some(s.site_theme.at))
            });
        }
        if rt.state.edit.range() != rt.state.last_range {
            moves.update_if(|s, _| state::moved(s));
        }
        state::sync_page_colors(&rt.state);
        // Chromium's page paints only while it is drawn, at the window's scale.
        if let Some(page) = &rt.state.page {
            page.set_view(state::page_shown(&rt.state), rt.window_scale());
        }
        // What the page's press does next: its own, or closing what is open over the window (or
        // nothing, with the theme picker open).
        covered_flag.store(state::covered(&rt.state), std::sync::atomic::Ordering::Relaxed);
    })
    .on_window(move |window| {
        if let Ok(mut w) = main_window.lock() {
            *w = Some(window.clone());
        }
        // RUBRIC_NO_PAGE=1 leaves the page pane empty: to compare typing without the web view.
        if std::env::var_os("RUBRIC_NO_PAGE").is_some() {
            return;
        }
        // RUBRIC_PAGE=chromium: offscreen Chromium, drawn by Rune in the page pane.
        if rubric_app::chromium::wanted() {
            #[cfg(all(feature = "chromium", target_os = "linux"))]
            start_chromium(handle.clone(), begun);
            #[cfg(not(all(feature = "chromium", target_os = "linux")))]
            eprintln!("page: RUBRIC_PAGE=chromium needs a build with --features chromium");
            return;
        }
        let Some(id) = x11_id(window) else {
            eprintln!("page: the web view attaches to an X11 window only, for now");
            return;
        };
        // The web view starts at once, empty; the page's address comes from the server.
        // With the time since the top of `main`, for task 5's measure.
        let load_handle = handle.clone();
        let loaded = move |url: String| {
            if url != "about:blank" {
                eprintln!("page loaded {url} {} ms", begun.elapsed().as_millis());
                rubric_app::trace::say(|| format!("page   loaded {url}"));
                load_handle.update_if(move |s, _| {
                    state::page_loaded(s, &url);
                    false
                });
            }
        };
        let deaths = handle.clone();
        let died = move |reason: String| {
            deaths.update(move |s, _| {
                state::page_died(s, &reason);
            });
        };
        let press_handle = handle.clone();
        let pressed = move || {
            press_handle.update_if(|s, tx| {
                let had_overlay = s.drawer.open || rubric_app::toolbar::view_open(s) || rubric_app::post::open(s);
                state::page_pressed_tx(s, tx);
                had_overlay
            });
        };
        let key_handle = handle.clone();
        let on_key = move |ev| {
            key_handle.update(move |s, tx| {
                s.page_has_keys = false;
                tx.send_key(ev);
            });
        };
        let outside_handle = handle.clone();
        let outside = move || {
            outside_handle.update(|s, tx| state::page_pressed_covered(s, tx));
        };
        // Ctrl+wheel over the page: the pointer is in the web view, which sits at `bounds`.
        let zoom_handle = handle.clone();
        let zoomed = move |steps: f64, x: f64, y: f64| {
            zoom_handle.update(move |s, tx| {
                let scale = tx.scale();
                let at = s.bounds.get().map_or((0.0, 0.0), |(bx, by, _, _)| (bx as f32 / scale, by as f32 / scale));
                state::page_wheel_zoom(s, steps, (at.0 + x as f32, at.1 + y as f32));
                rubric_app::toolbar::refresh_view_panel(s);
            });
        };
        // A link clicked in the page: the site's own opens its document in the writing too;
        // anything else goes to the system browser.
        let link_handle = handle.clone();
        let link = move |path: String| {
            rubric_app::trace::say(|| format!("page   link {path}"));
            link_handle.update(move |s, tx| {
                state::page_link(s, &path, tx);
            });
        };
        let external = move |url: String| {
            rubric_app::sites::open_in_browser(&url);
        };
        let window_scale = window.scale().unwrap_or(1.0);
        let page = Page::attach(id, window_scale, "about:blank", loaded, |e| eprintln!("page failed: {e}"), died, pressed, on_key, page_covered.clone(), outside, zoomed, link, external);
        handle.update(move |s, tx| state::page_attached(s, page, tx.scale()));
    })
    // Linux runs `on_close` when the window closes but not `on_quit`, so the server and the page go here.
    .on_close(|s, _| quit(s))
    .on_quit(|s, _| quit(s))
    .run();
}

/// Starts Chromium once Rune knows the GPU it draws on, which picks Chromium's switches, fixed
/// when it starts. Rune paints the first frames on the CPU and makes its Vulkan device after, so
/// this waits for it, at most `WAIT`; past that Chromium starts without knowing.
#[cfg(all(feature = "chromium", target_os = "linux"))]
fn start_chromium(handle: rune::AppHandle<State>, begun: std::time::Instant) {
    const WAIT: std::time::Duration = std::time::Duration::from_millis(1500);
    let _ = std::thread::Builder::new().name("page-start".into()).spawn(move || {
        let waited = std::time::Instant::now();
        while rune::native_surface::linux::import_target().is_none() && waited.elapsed() < WAIT {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        eprintln!("page: waited {} ms for the GPU", waited.elapsed().as_millis());
        let app = handle.clone();
        // CEF starts on the main thread.
        handle.update(move |s, tx| match rubric_app::chromium::attach(app, tx.scale() as f64, begun) {
            Ok(page) => state::page_attached(s, Page::Chromium(page), tx.scale()),
            Err(e) => eprintln!("page failed: {e}"),
        });
    });
}

/// Saves and closes what the app holds, then ends Chromium: `run` does not return.
fn quit(s: &mut State) {
    state::shut(s);
    #[cfg(all(feature = "chromium", target_os = "linux"))]
    rubric_app::chromium::shutdown();
}

#[cfg(test)]
mod tests {
    use super::stand_in;
    use std::ffi::OsStr;

    fn args(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn the_real_server_is_the_default_and_live_changes_nothing() {
        assert!(!stand_in(&args(&["post.md"]), None));
        assert!(!stand_in(&args(&["post.md", "--live"]), None));
        assert!(!stand_in(&args(&[]), Some(OsStr::new(""))));
        assert!(!stand_in(&args(&[]), Some(OsStr::new("0"))));
    }

    #[test]
    fn the_flag_or_the_variable_starts_the_stand_in_either_winning() {
        assert!(stand_in(&args(&["--stub", "post.md"]), None));
        assert!(stand_in(&args(&["post.md"]), Some(OsStr::new("1"))));
        assert!(stand_in(&args(&["--live", "--stub"]), Some(OsStr::new("0"))));
        assert!(stand_in(&args(&["--live"]), Some(OsStr::new("1"))));
    }
}

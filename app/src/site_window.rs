//! Site settings: the site's name, its address and where it is published, in a window of its own
//! like Settings. The drawer's sliders and Publish's `Change…` open it. Nothing is written until
//! Save; Cancel, Esc and its close write nothing.
//!
//! The main window keeps the site's values (`SiteSettings`, in `State`) and sends them as a
//! `Snapshot`; the window sends back what was asked (`Ask`).

use std::path::{Path, PathBuf};

use rune::{Cx, El, FileDialogOptions, Key, KeyEvent, Spring, TextEdit, Tx, col, el, icon, row, text, text_input};

use crate::chrome;
use crate::fonts;
use crate::theme::{Look, Palette};
use crate::tip::Tips;

/// The window's one size.
pub const WINDOW_WIDTH: f32 = 480.0;
pub const WINDOW_HEIGHT: f32 = 300.0;
/// The label column, as Settings'.
const LABEL: f32 = 112.0;

/// Where the window opens: centered over the main window's content.
pub fn centered_over(content_position: (i32, i32), content_size: (u32, u32), scale: f64) -> (i32, i32) {
    let w = (f64::from(WINDOW_WIDTH) * scale).round() as i32;
    let h = (f64::from(WINDOW_HEIGHT) * scale).round() as i32;
    (
        content_position.0 + (content_size.0 as i32 - w) / 2,
        content_position.1 + ((content_size.1 as i32 - h) / 2).max(0),
    )
}

/// What the window asks of the main window.
#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    /// Write these: the name, the address as typed, and the folder Publish builds into.
    Save { name: String, address: String, folder: Option<PathBuf> },
}

/// What the window shows, from the main window. `fresh`: it is opening, so the fields start over.
#[derive(Clone, Default)]
pub struct Snapshot {
    pub look: Option<Look>,
    pub fresh: bool,
    pub name: String,
    pub address: String,
    pub folder: Option<PathBuf>,
    pub error: Option<String>,
}

/// The window's own state: what was sent and what is being typed.
pub struct SiteWindow {
    pub look: Look,
    pub system_dark: bool,
    pub shown: Snapshot,
    pub name_edit: TextEdit,
    pub address_edit: TextEdit,
    /// The folder chosen here, not yet saved.
    pub folder: Option<PathBuf>,
    /// The folder is being typed (no folder chooser answered).
    pub typing: bool,
    pub folder_edit: TextEdit,
    pub folder_error: Option<String>,
    pub hover: Option<String>,
    pub tips: Tips,
    pub to_main: Option<Box<dyn Fn(Ask)>>,
    pub on_hidden: Option<Box<dyn Fn()>>,
}

impl Default for SiteWindow {
    fn default() -> Self {
        let wanted = std::env::var("RUBRIC_APP_THEME").ok().filter(|v| !v.is_empty());
        SiteWindow {
            look: Look::load(crate::theme::config_dir(), wanted, crate::theme::Mode::from_env()),
            system_dark: false,
            shown: Snapshot::default(),
            name_edit: TextEdit::new(""),
            address_edit: TextEdit::new(""),
            folder: None,
            typing: false,
            folder_edit: TextEdit::new(""),
            folder_error: None,
            hover: None,
            tips: Tips::default(),
            to_main: None,
            on_hidden: None,
        }
    }
}

impl crate::tip::HasTips for SiteWindow {
    fn tips(&mut self) -> &mut Tips {
        &mut self.tips
    }
}

fn at_end(t: &str) -> TextEdit {
    let mut e = TextEdit::new(t.to_string());
    e.set_caret(e.text.len());
    e
}

impl SiteWindow {
    /// What the main window sent. Opening, the fields take its values; after a refused save only
    /// its sentence changes.
    pub fn apply(&mut self, mut snap: Snapshot, tx: &mut Tx) {
        if let Some(look) = snap.look.take() {
            self.look = look;
        }
        if snap.fresh {
            self.name_edit = at_end(&snap.name);
            self.address_edit = at_end(&snap.address);
            self.folder = snap.folder.clone();
            self.typing = false;
            self.folder_error = None;
            tx.focus("site-name", false);
        }
        self.shown = snap;
    }

    /// The window closed: nothing typed is kept, and the main window is told.
    pub fn on_closed(&mut self) {
        if let Some(cb) = &self.on_hidden {
            cb();
        }
        self.typing = false;
        self.folder_error = None;
        self.hover = None;
    }

    /// Save: everything as it stands here, a typed folder included.
    pub fn save(&mut self, tx: &mut Tx) {
        if self.typing {
            let raw = self.folder_edit.text.trim().to_string();
            if !raw.is_empty() {
                match crate::sites::typed_folder(&raw) {
                    Some(f) => self.folder = Some(f),
                    None => {
                        self.folder_error = Some(crate::sites::NOT_ABSOLUTE.into());
                        return;
                    }
                }
            }
            self.typing = false;
            tx.blur();
        }
        let ask = Ask::Save {
            name: self.name_edit.text.clone(),
            address: self.address_edit.text.clone(),
            folder: self.folder.clone(),
        };
        if let Some(cb) = &self.to_main {
            cb(ask);
        }
    }

    /// `Change…`: the folder chooser, or a typed folder when no chooser answers.
    pub fn change(&mut self, tx: &mut Tx) {
        let start = self.folder.clone().map(|f| if f.is_dir() { f } else { f.parent().map(Path::to_path_buf).unwrap_or(f) }).filter(|d| d.is_dir());
        let opts = FileDialogOptions { title: "Publish to".into(), directory: start, ..Default::default() };
        tx.open_folder(opts, |w: &mut SiteWindow, res, tx| match res {
            Ok(Some(path)) => w.folder = Some(path),
            Ok(None) => {}
            Err(_) => w.type_folder(tx),
        });
    }

    /// The folder as a field.
    pub fn type_folder(&mut self, tx: &mut Tx) {
        self.typing = true;
        self.folder_error = None;
        self.folder_edit = at_end(&self.folder.as_deref().map(crate::sites::shorten_home).unwrap_or_default());
        tx.focus("site-folder-input", false);
    }

    fn close(&mut self, tx: &mut Tx) {
        self.on_closed();
        tx.close_window();
    }
}

/// The window's keys: Esc steps out of a typed folder, then closes; Ctrl+W closes; Return saves;
/// Tab moves between the fields.
pub fn key(w: &mut SiteWindow, ev: &KeyEvent, tx: &mut Tx) -> bool {
    tx.color_motion(Spring::NONE);
    if ev.mods.cmd && !ev.mods.shift && !ev.mods.alt && ev.key == Key::Command('w') {
        w.close(tx);
        return true;
    }
    if ev.mods.cmd && ev.key == Key::Command('s') {
        w.save(tx);
        return true;
    }
    if ev.mods.cmd || ev.mods.ctrl || ev.mods.alt {
        return false;
    }
    match ev.key {
        Key::Escape if w.typing => {
            w.typing = false;
            w.folder_error = None;
            tx.blur();
            true
        }
        Key::Escape => {
            w.close(tx);
            true
        }
        Key::Enter => {
            w.save(tx);
            true
        }
        Key::Tab => {
            let next = if w.name_edit.focused { "site-address" } else { "site-name" };
            tx.focus(next, false);
            true
        }
        _ => false,
    }
}

/// A row of the window: its label in the left column, `body` beside it, a hairline under.
fn section(key: &str, label: &str, body: El, p: &Palette) -> El {
    row().key(key.to_string()).w_full().py(12.0).px(20.0).gap(12.0).items_start()
        .border_sides([0.0, 0.0, 1.0, 0.0], p.line)
        .child(row().w(LABEL).h(28.0).center_y().child(text(label.to_string()).font(fonts::caption(400.0)).color(p.ink2)))
        .child(col().grow(1.0).min_w(0.0).gap(6.0).child(body))
}

/// A one-line field, 28 high.
fn field(w: &SiteWindow, key: &'static str, label: &'static str, edit: fn(&mut SiteWindow) -> &mut TextEdit, value: &TextEdit, hint: &'static str, p: &Palette) -> El {
    let _ = w;
    let input = text_input(value, fonts::ui(400.0))
        .key(key)
        .label(label)
        .single_line()
        .w_full()
        .color(p.ink)
        .caret(p.accent, p.accent.alpha(0.25))
        .placeholder(hint, p.ink3)
        .on_edit(edit)
        .on_submit(|w: &mut SiteWindow, tx| w.save(tx))
        .on_input_key(key_of);
    row().w_full().h(28.0).px(9.0).center_y().radius(6.0).fill(p.bg).border(1.0, p.line).child(input)
}

fn key_of(w: &mut SiteWindow, ev: &KeyEvent, tx: &mut Tx) -> bool {
    key(w, ev, tx)
}

pub fn view(w: &SiteWindow, cx: &mut Cx<SiteWindow>) -> El {
    let sys_dark = cx.system_dark();
    let p = w.look.palette;
    let linux = cfg!(target_os = "linux");
    let title = if w.shown.name.is_empty() { "Site settings" } else { w.shown.name.as_str() };

    let close = linux.then(|| {
        chrome::close("site-close", w.hover.as_deref() == Some("site-close"), &p)
            .on_hover_change(|w: &mut SiteWindow, over, tx| {
                tx.color_motion(Spring::NONE);
                w.hover = over.then(|| "site-close".into());
            })
            .on_press(|w: &mut SiteWindow, tx: &mut rune::Tx| w.close(tx))
    });
    let bar = chrome::window_bar("site-bar", title, close, &p);

    let name = field(w, "site-name", "Name", |w| &mut w.name_edit, &w.name_edit, "Name", &p);
    let address = field(w, "site-address", "Address", |w| &mut w.address_edit, &w.address_edit, "example.com", &p);

    // `Publish to`: one place, `Folder`, with its folder and `Change…`.
    let place = if w.typing {
        let input = text_input(&w.folder_edit, fonts::caption(400.0))
            .key("site-folder-input")
            .label("Folder")
            .single_line()
            .w_full()
            .color(p.ink)
            .caret(p.accent, p.accent.alpha(0.25))
            .placeholder("Folder", p.ink3)
            .on_edit(|w: &mut SiteWindow| &mut w.folder_edit)
            .on_submit(|w: &mut SiteWindow, tx| w.save(tx))
            .on_input_key(key_of);
        row().grow(1.0).min_w(0.0).h(26.0).px(8.0).center_y().radius(4.0).fill(p.bg).border(1.0, p.line).child(input)
    } else {
        let shown = w.folder.as_deref().map(crate::sites::shorten_home).unwrap_or_default();
        row().grow(1.0).min_w(0.0).center_y()
            .child(text(shown).key("site-folder").font(fonts::caption(400.0)).color(p.ink2).truncate().shrink())
    };
    let folder = row().key("site-folder-row").w_full().h(32.0).pl(10.0).pr(3.0).gap(8.0).center_y().radius(6.0).border(1.0, p.line)
        .child(icon(&crate::icons::FOLDER, crate::icons::PICKER).color(p.ink2))
        .child(text("Folder").font(fonts::ui(400.0)).color(p.ink))
        .child(place)
        .child(chrome::secondary("site-folder-change", "Change…", None, &p).on_press(|w: &mut SiteWindow, tx: &mut rune::Tx| w.change(tx)));
    let mut publish_to = col().w_full().gap(6.0).child(folder);
    if let Some(err) = &w.folder_error {
        publish_to = publish_to.child(text(err.clone()).key("site-folder-error").font(fonts::caption(400.0)).color(p.fail));
    }

    let mut foot = row().key("site-foot").w_full().px(20.0).py(14.0).gap(8.0).center_y();
    if let Some(err) = &w.shown.error {
        foot = foot.child(text(err.clone()).key("site-error").font(fonts::caption(400.0)).color(p.fail).wrap().grow(1.0).min_w(0.0));
    } else {
        foot = foot.child(el().grow(1.0));
    }
    foot = foot
        .child(chrome::secondary("site-cancel", "Cancel", None, &p).on_press(|w: &mut SiteWindow, tx: &mut rune::Tx| w.close(tx)))
        .child(chrome::primary("site-save", "Save", true, &p).on_press(|w: &mut SiteWindow, tx: &mut rune::Tx| w.save(tx)));

    let mut root = col().key("site-window").w_full().h_full().fill(p.pop)
        .border(if linux { 1.0 } else { 0.0 }, p.line)
        .child(bar)
        .child(section("site-name-row", "Name", name, &p))
        .child(section("site-address-row", "Address", address, &p))
        .child(section("site-publish-row", "Publish to", publish_to, &p))
        .child(el().grow(1.0))
        .child(foot);
    if w.system_dark != sys_dark {
        root = root.child(
            el().key(format!("site-sys-dark-{sys_dark}")).absolute(0.0, 0.0).w(0.0).h(0.0)
                .on_mount(move |w: &mut SiteWindow, tx| {
                    tx.color_motion(Spring::NONE);
                    w.system_dark = sys_dark;
                    w.look.apply_system_dark(sys_dark);
                }),
        );
    }
    crate::at_once(rune_kit::root(root, crate::tip::layer::<SiteWindow>(&w.tips, &p)))
}

/// For `--window site --snap`.
fn scene(w: &mut SiteWindow) {
    let folder = PathBuf::from(format!("{}/Sites/first-kitchen/public", std::env::var("HOME").unwrap_or_default()));
    w.shown = Snapshot { look: None, fresh: false, name: "First Kitchen".into(), address: "firstkitchen.blog".into(), folder: Some(folder.clone()), error: None };
    w.name_edit = at_end("First Kitchen");
    w.address_edit = at_end("firstkitchen.blog");
    w.folder = Some(folder);
}

/// The window's `--snap` scenes.
pub const SCENES: &[(&str, fn(&mut SiteWindow))] = &[
    ("site", scene),
    ("site-refused", |w| {
        scene(w);
        w.shown.error = Some("hugo.toml could not be read.".into());
    }),
    ("site-typed", |w| {
        scene(w);
        w.typing = true;
        w.folder_edit = TextEdit::new("site-out");
        w.folder_error = Some(crate::sites::NOT_ABSOLUTE.into());
    }),
];

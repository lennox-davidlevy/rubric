//! The page: a wry web view attached as an X11 child of Rune's window, owned by a thread of
//! its own that runs GTK, so typing never waits on the web view. Linux (X11) only: on other
//! systems `attach` reports that it cannot, and the app runs without the page. With
//! `RUBRIC_PAGE=chromium` in a build with the `chromium` feature, it is offscreen Chromium drawn
//! by Rune instead (`crate::chromium`).

/// Physical pixels.
#[derive(Clone, Debug, PartialEq)]
pub enum PageCmd {
    Bounds { x: i32, y: i32, w: u32, h: u32 },
    /// Moves the child window without resizing or calling `size_allocate` (zero WebKit relayout).
    Move { x: i32, y: i32 },
    Load(String),
    /// Audio and video off in the view's settings, for the rest of the run.
    MediaOff,
    /// The address the view had, loaded again.
    Reload,
    /// Web view zoom factor (1.0 = 100%). Used only at 100% and over; under it the frame scales.
    Zoom(f64),
    /// The site's page in the frame: `width` points wide (0 fills the view, unscaled), drawn at
    /// `scale`. `anchor`, a point in the view, stays over the same place in the page.
    Frame { width: f32, scale: f32, anchor: Option<(f32, f32)> },
    /// The ground around the sheet and its hairline, as CSS colors.
    Colors { ground: String, line: String },
    /// Whether the page holds keyboard input (true after a press in the page, false after the
    /// next press in the app).
    Keys(bool),
    Close,
}

/// The page the web view holds: one frame with the site's page at `url` inside it. With a
/// `width`, the frame is that many points wide and scaled by `scale`, centered on the `ground`
/// with a `line` either side, so a page pulled back keeps its own layout: its viewport stays the
/// real width and nothing rewraps. With none (0), the frame fills the view, unscaled. Loaded with
/// the site's origin as its address, so its script reaches the frame's scroll. It waits for the
/// server to answer before loading the page, and says each page the frame loads (`loaded: <url>`).
pub fn frame_html(url: &str, width: f32, scale: f32, ground: &str, line: &str) -> String {
    frame_html_for(url, width, scale, ground, line, false, None)
}

/// `frame_html`, with the frame's media kept from playing by itself when `media_off`, laid out in
/// the pane of a larger view when given them (`size_call`).
pub fn frame_html_for(url: &str, width: f32, scale: f32, ground: &str, line: &str, media_off: bool, size: Option<([i32; 2], [i32; 2])>) -> String {
    // A JSON string, with `<` escaped so nothing in it can close the script.
    let js = |v: &str| serde_json::to_string(v).unwrap_or_else(|_| "\"\"".into()).replace('<', "\\u003c");
    FRAME_HTML
        .replace("__ALLOW__", if media_off { r#" allow="autoplay 'none'""# } else { "" })
        .replace("__URL__", &js(url))
        .replace("__WIDTH__", &format!("{width}"))
        .replace("__SCALE__", &format!("{scale}"))
        .replace("__GROUND__", &js(ground))
        .replace("__LINE__", &js(line))
        .replace("__SIZE__", &size.map_or("null".into(), |([w, h], [vw, vh])| format!("[{w},{h},{vw},{vh}]")))
}

/// The origin a frame page is loaded at: `http://127.0.0.1:1415/` for any address on it.
pub fn frame_origin(url: &str) -> Option<String> {
    let rest = url.strip_prefix("http://").or_else(|| url.strip_prefix("https://"))?;
    let scheme = &url[..url.len() - rest.len()];
    let host = rest.split('/').next().filter(|h| !h.is_empty())?;
    Some(format!("{scheme}{host}/"))
}

/// Where a link clicked in the page goes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LinkTarget {
    /// The site's own address: its path, with any query and fragment.
    Internal(String),
    /// Somewhere else, for the system browser.
    External(String),
    /// Nowhere (`tel:`, `javascript:`, `file:` and the like).
    Ignore,
}

/// Classifies `uri`, a link clicked in a page served at `origin` (`http://127.0.0.1:1415/`).
pub fn link_target(origin: Option<&str>, uri: &str) -> LinkTarget {
    if let Some(origin) = origin
        && frame_origin(uri).as_deref() == Some(origin)
    {
        let rest = &uri[origin.trim_end_matches('/').len()..];
        return LinkTarget::Internal(if rest.is_empty() { "/".into() } else { rest.to_string() });
    }
    if crate::sites::opens_in_browser(uri) {
        LinkTarget::External(uri.to_string())
    } else {
        LinkTarget::Ignore
    }
}

/// The script call that sets the frame: `rubricFrame(width, scale, x, y)`.
pub fn frame_call(width: f32, scale: f32, anchor: Option<(f32, f32)>) -> String {
    match anchor {
        Some((x, y)) => format!("window.rubricFrame&&rubricFrame({width},{scale},{x},{y})"),
        None => format!("window.rubricFrame&&rubricFrame({width},{scale})"),
    }
}

/// The script call that lays the frame page out in the top left `pane` points of its `view`
/// points: the view is kept larger so a pane resize does not resize it.
pub fn size_call(pane: [i32; 2], view: [i32; 2]) -> String {
    format!("window.rubricSize&&rubricSize({},{},{},{})", pane[0], pane[1], view[0], view[1])
}

/// The script call that sets the ground and the sheet's hairline.
pub fn colors_call(ground: &str, line: &str) -> String {
    let js = |v: &str| serde_json::to_string(v).unwrap_or_else(|_| "\"\"".into());
    format!("window.rubricColors&&rubricColors({},{})", js(ground), js(line))
}

const FRAME_HTML: &str = r#"<!doctype html>
<html><head><meta charset="utf-8">
<style>
html,body{margin:0;height:100%;overflow:hidden}
#v{width:100%;height:100%;overflow-x:auto;overflow-y:hidden}
#v::-webkit-scrollbar{display:none}
#w{height:100%;margin:0 auto;overflow:hidden}
#f{border:0;display:block;transform-origin:0 0}
</style></head>
<body><div id="v"><div id="w"><iframe id="f"__ALLOW__></iframe></div></div>
<script>
(() => {
  const f = document.getElementById("f"), w = document.getElementById("w"), v = document.getElementById("v");
  let width = __WIDTH__, scale = __SCALE__, line = __LINE__, size = __SIZE__;
  // The pane, in the page's own pixels: from `size` ([pane w, h, view w, h] in points, so the
  // page's zoom is kept) when the app gives one, else the window.
  const vw = () => size ? Math.round(size[0] * innerWidth / size[2]) : innerWidth;
  const vh = () => size ? Math.round(size[1] * innerHeight / size[3]) : innerHeight;
  // The sheet's left edge in the pane, and the room either side of it.
  const left = () => Math.max(0, (vw() - w.offsetWidth) / 2) - v.scrollLeft;
  const lay = () => {
    v.style.width = size ? vw() + "px" : "";
    v.style.height = size ? vh() + "px" : "";
    if (!width) {
      w.style.width = "100%";
      w.style.boxShadow = "none";
      f.style.width = "100%";
      f.style.height = "100%";
      f.style.transform = "none";
      return;
    }
    const sw = Math.round(width * scale);
    w.style.width = sw + "px";
    w.style.boxShadow = sw < vw() ? `-1px 0 0 ${line}, 1px 0 0 ${line}` : "none";
    f.style.width = width + "px";
    if (Math.abs(scale - 1) < 1e-4) {
      f.style.height = "100%";
      f.style.transform = "none";
    } else {
      f.style.height = vh() / scale + "px";
      f.style.transform = `scale(${scale})`;
    }
  };
  window.rubricColors = (ground, l) => {
    document.documentElement.style.background = ground;
    line = l;
    lay();
  };
  window.rubricFrame = (nw, ns, ax, ay) => {
    const was = scale, sameWidth = nw === width && width > 0 && was > 0;
    let sy = null, cx = null;
    if (ax !== undefined && sameWidth) {
      try { const win = f.contentWindow; sy = win.scrollY + ay / was - ay / ns; } catch {}
      cx = (ax - left()) / was;
    }
    const changed = nw !== width || ns !== scale;
    width = nw;
    scale = ns;
    lay();
    if (sy !== null) try { const win = f.contentWindow; win.scrollTo(win.scrollX, Math.max(0, sy)); } catch {}
    if (cx !== null) v.scrollLeft = Math.max(0, cx * ns - ax);
    else if (changed) { mid = 0.5; keep(); }
  };
  // Where in the sheet the view's middle is, kept when the sheet or the view changes size.
  let mid = 0.5;
  const keep = () => { v.scrollLeft = Math.max(0, mid * v.scrollWidth - v.clientWidth / 2); };
  v.addEventListener("scroll", () => {
    if (v.scrollWidth > v.clientWidth) mid = (v.scrollLeft + v.clientWidth / 2) / v.scrollWidth;
  }, { passive: true });
  addEventListener("resize", () => { lay(); keep(); });
  window.rubricSize = (w, h, vw, vh) => { size = [w, h, vw, vh]; lay(); keep(); };
  // The wheel over the ground scrolls the page, as it does over the sheet.
  addEventListener("wheel", (e) => {
    if (e.ctrlKey || !width || Math.abs(e.deltaY) <= Math.abs(e.deltaX)) return;
    try { f.contentWindow.scrollBy(0, e.deltaY / scale); } catch {}
  }, { passive: true });
  rubricColors(__GROUND__, line);
  // To the app: WebKit's message handler, else Chromium's console with a `rubric:` prefix.
  const say = (m) => { if (window.ipc) window.ipc.postMessage(m); else console.debug("rubric:" + m); };
  f.addEventListener("load", () => {
    try { say("loaded: " + f.contentWindow.location.href); } catch {}
  });
  const src = __URL__;
  let tries = 40;
  // Hugo answers 404 for a page just written until it has built it (the sample, a new post).
  const again = () => { if (tries-- > 0) setTimeout(go, 80); else f.src = src; };
  const go = () => fetch(src, { method: "HEAD", cache: "no-store" }).then(
    (r) => { if (r.ok) f.src = src; else again(); },
    again,
  );
  go();
})();
</script></body></html>
"#;

/// How long after the page is loaded again a second death of its process stops it.
pub const AGAIN_MS: u64 = 10_000;

/// What the app does when the page's process dies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Death {
    /// Media off, then the address loaded again.
    Restart,
    /// Left stopped until the writer reloads it.
    Stop,
}

/// The page's process over the run: whether media was turned off, when the page was last
/// loaded again, and whether it is stopped. Plain data, so the tests need no window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Life {
    pub media_off: bool,
    pub again_ms: Option<u64>,
    pub stopped: bool,
}

impl Life {
    /// The process died at `now_ms`: restarted unless it was loaded again under `AGAIN_MS` ago.
    pub fn died(&mut self, now_ms: u64) -> Death {
        if self.stopped || self.again_ms.is_some_and(|t| now_ms.saturating_sub(t) < AGAIN_MS) {
            self.stopped = true;
            return Death::Stop;
        }
        self.media_off = true;
        self.again_ms = Some(now_ms);
        Death::Restart
    }

    /// The writer reloads a stopped page at `now_ms`; false when it is not stopped.
    pub fn reload(&mut self, now_ms: u64) -> bool {
        if !self.stopped {
            return false;
        }
        self.stopped = false;
        self.again_ms = Some(now_ms);
        true
    }
}

/// GDK's window scale for the page, from `window_scale`, the device pixels per point Rune draws
/// the app's window at. Set in place of whatever `GDK_SCALE` says, so one CSS pixel in the page is
/// one app point: with `GDK_SCALE=2` on a display at scale 1, WebKit would draw every CSS pixel
/// as two device pixels, and the frame, its steps and the page's width, all given in points,
/// would be twice their size. GDK takes whole scales only, so a fractional one is rounded down.
pub fn gdk_window_scale(window_scale: f64) -> i32 {
    if !window_scale.is_finite() {
        return 1;
    }
    ((window_scale + 1e-3).floor() as i32).clamp(1, 32)
}

/// The page: the WebKit view, or offscreen Chromium (`RUBRIC_PAGE=chromium`).
#[cfg(target_os = "linux")]
pub enum Page {
    WebKit(linux::WebKit),
    #[cfg(feature = "chromium")]
    Chromium(crate::chromium::Page),
}

#[cfg(target_os = "linux")]
impl Page {
    /// The WebKit page (`linux::WebKit::attach`).
    #[allow(clippy::too_many_arguments)]
    pub fn attach(
        parent_x11_window: u32,
        window_scale: f64,
        url: &str,
        loaded: impl Fn(String) + Send + 'static,
        failed: impl FnOnce(String) + Send + 'static,
        died: impl Fn(String) + Send + 'static,
        pressed: impl Fn() + Send + 'static,
        key: impl Fn(rune::KeyEvent) + Send + 'static,
        covered: std::sync::Arc<std::sync::atomic::AtomicBool>,
        outside: impl Fn() + Send + 'static,
        zoomed: impl Fn(f64, f64, f64) + Send + 'static,
        link: impl Fn(String) + Send + 'static,
        external: impl Fn(String) + Send + 'static,
    ) -> Page {
        Page::WebKit(linux::WebKit::attach(parent_x11_window, window_scale, url, loaded, failed, died, pressed, key, covered, outside, zoomed, link, external))
    }

    pub fn send(&self, cmd: PageCmd) {
        match self {
            Page::WebKit(p) => p.send(cmd),
            #[cfg(feature = "chromium")]
            Page::Chromium(p) => p.send(cmd),
        }
    }

    pub fn close(self) {
        match self {
            Page::WebKit(p) => p.close(),
            #[cfg(feature = "chromium")]
            Page::Chromium(p) => p.close(),
        }
    }

    /// Chromium's surfaces for the page and an open `<select>`; none for WebKit, which draws
    /// in a window of its own.
    pub fn surfaces(&self) -> Option<(&rune::NativeSurface, &rune::NativeSurface)> {
        match self {
            Page::WebKit(_) => None,
            #[cfg(feature = "chromium")]
            Page::Chromium(p) => Some(p.surfaces()),
        }
    }

    /// Pointer, keys and the input method for Chromium's page, from its element.
    pub fn input(&self, input: crate::chromium::Input) {
        match self {
            Page::WebKit(_) => drop(input),
            #[cfg(feature = "chromium")]
            Page::Chromium(p) => p.input(input),
        }
    }

    /// Whether Chromium's page is drawn, at the window's `scale`.
    pub fn set_view(&self, shown: bool, scale: f32) {
        match self {
            Page::WebKit(_) => {}
            #[cfg(feature = "chromium")]
            Page::Chromium(p) => p.set_view(shown, scale),
        }
        let _ = (shown, scale);
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;
    use std::sync::mpsc::{self, Receiver, Sender};

    use gtk::{gdk, gio, glib, prelude::*};
    use raw_window_handle::{
        HandleError, HasWindowHandle, RawWindowHandle, WindowHandle, XlibWindowHandle,
    };
    use wry::dpi::{PhysicalPosition, PhysicalSize};
    use webkit2gtk::{
        NavigationPolicyDecision, NavigationPolicyDecisionExt, NavigationType, PolicyDecisionExt, PolicyDecisionType,
        SettingsExt, URIRequestExt, WebViewExt,
    };
    use wry::{Rect, WebView, WebViewBuilder, WebViewExtUnix};

    use super::PageCmd;

    pub struct WebKit {
        tx: Sender<PageCmd>,
        thread: Option<std::thread::JoinHandle<()>>,
    }

    /// The parent window, rebuilt from its X11 id on the page's thread.
    struct Parent(u32);

    impl HasWindowHandle for Parent {
        fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
            let raw = RawWindowHandle::Xlib(XlibWindowHandle::new(self.0 as _));
            // SAFETY: the id names Rune's window, which outlives the web view: `Close` is sent and
            // the thread joined before the app's window goes.
            Ok(unsafe { WindowHandle::borrow_raw(raw) })
        }
    }

    struct Owned {
        view: WebView,
        rx: Receiver<PageCmd>,
        keys_held: Rc<Cell<bool>>,
        /// The frame's width and scale last set, for a frame page loaded afresh.
        frame: Cell<(f32, f32)>,
        /// The ground and hairline last set.
        colors: RefCell<(String, String)>,
        /// The address the frame holds: the one last loaded in it, else the one asked for.
        inner: RefCell<Option<String>>,
        /// The site's origin (`http://127.0.0.1:1415/`) while the frame holds one of its pages.
        site_origin: RefCell<Option<String>>,
    }

    thread_local! {
        static OWNED: RefCell<Option<Owned>> = const { RefCell::new(None) };
    }

    impl WebKit {
        /// Returns at once. The web view is made on its own thread; `loaded` is called there with
        /// each URL that finishes loading, `failed` once if it cannot attach, `died` each time
        /// the web view's process ends (a crash, or the system ending it) with the reason,
        /// `pressed` when a pointer press lands in the page (giving it keys), and `key` for every
        /// key event delivered to the page's X11 window while the page does not hold keys. While
        /// `covered` is set (something open over the window), a press in the page is the page's
        /// no longer: it and its release stop before WebKit, and `outside` is called instead.
        /// `zoomed` is called for Ctrl+wheel over the page, which never reaches WebKit, with the
        /// wheel's steps (down is positive) and the pointer in the view, in points. The page
        /// draws at `window_scale`, the app window's own scale (`gdk_window_scale`). A link the
        /// writer clicks in the page goes to `link` with its path when it is the site's (the
        /// frame follows it), and to `external` when it is for the system browser (the frame
        /// stays).
        #[allow(clippy::too_many_arguments)]
        pub fn attach(
            parent_x11_window: u32,
            window_scale: f64,
            url: &str,
            loaded: impl Fn(String) + Send + 'static,
            failed: impl FnOnce(String) + Send + 'static,
            died: impl Fn(String) + Send + 'static,
            pressed: impl Fn() + Send + 'static,
            key: impl Fn(rune::KeyEvent) + Send + 'static,
            covered: std::sync::Arc<std::sync::atomic::AtomicBool>,
            outside: impl Fn() + Send + 'static,
            zoomed: impl Fn(f64, f64, f64) + Send + 'static,
            link: impl Fn(String) + Send + 'static,
            external: impl Fn(String) + Send + 'static,
        ) -> WebKit {
            let (tx, rx) = mpsc::channel();
            let url = url.to_string();
            let thread = std::thread::Builder::new()
                .name("page".into())
                .spawn(move || {
                    if let Err(e) = gtk::init() {
                        failed(format!("gtk::init: {e}"));
                        return;
                    }
                    // The app window's scale, not GDK_SCALE's, before the web view is made. Fixed
                    // for this thread's display only: the environment, and with it the server and
                    // Hugo the app starts, is left as it was.
                    if let Some(display) = gdk::Display::default().and_then(|d| d.downcast::<gdkx11::X11Display>().ok()) {
                        display.set_window_scale(super::gdk_window_scale(window_scale));
                    }
                    let built = WebViewBuilder::new()
                        .with_url(&url)
                        .with_bounds(Rect {
                            position: PhysicalPosition::new(0, 0).into(),
                            size: PhysicalSize::new(1u32, 1u32).into(),
                        })
                        // The frame page says each page its frame loads; the main frame's own loads
                        // are the frame page's and say nothing about the site's page.
                        .with_ipc_handler(move |req| {
                            let body = req.body();
                            if let Some(rest) = body.strip_prefix("live: ") {
                                eprintln!("page: {rest}");
                            } else if let Some(url) = body.strip_prefix("loaded: ") {
                                OWNED.with(|o| {
                                    if let Some(owned) = o.borrow().as_ref() {
                                        *owned.inner.borrow_mut() = Some(url.to_string());
                                    }
                                });
                                loaded(url.to_string());
                            }
                        })
                        .build_as_child(&Parent(parent_x11_window));
                    match built {
                        Ok(view) => {
                            let webview = view.webview();
                            webview.connect_web_process_terminated(move |_, reason| died(format!("{reason:?}")));
                            // Links the writer clicks, and nothing else: the frame page's own loads,
                            // scripts moving the page and embeds loading are not `LinkClicked`.
                            webview.connect_decide_policy(move |_, decision, kind| {
                                let new_window = match kind {
                                    PolicyDecisionType::NavigationAction => false,
                                    PolicyDecisionType::NewWindowAction => true,
                                    _ => return false,
                                };
                                let Some(nav) = decision.downcast_ref::<NavigationPolicyDecision>() else { return false };
                                let Some(action) = nav.navigation_action() else { return false };
                                if action.navigation_type() != NavigationType::LinkClicked {
                                    return false;
                                }
                                let Some(uri) = action.request().and_then(|r| r.uri()) else { return false };
                                let origin = OWNED.with(|o| o.borrow().as_ref().and_then(|w| w.site_origin.borrow().clone()));
                                match super::link_target(origin.as_deref(), &uri) {
                                    super::LinkTarget::Internal(path) => {
                                        if new_window {
                                            // Shown in the frame, as a plain click is.
                                            decision.ignore();
                                            let url = format!("{}{}", origin.as_deref().unwrap_or("").trim_end_matches('/'), path);
                                            OWNED.with(|o| {
                                                if let Some(owned) = o.borrow().as_ref() {
                                                    *owned.inner.borrow_mut() = Some(url.clone());
                                                    load_frame(owned, &url);
                                                }
                                            });
                                        } else {
                                            decision.use_();
                                        }
                                        link(path);
                                    }
                                    super::LinkTarget::External(to) => {
                                        decision.ignore();
                                        external(to);
                                    }
                                    super::LinkTarget::Ignore => decision.ignore(),
                                }
                                true
                            });
                            let keys_held = Rc::new(Cell::new(false));
                            let on_key: Rc<dyn Fn(rune::KeyEvent)> = Rc::new(key);
                            if let Some(top) = webview.toplevel() {
                                hook_keys(&top, keys_held.clone(), on_key.clone());
                                if &top != webview.upcast_ref::<gtk::Widget>() {
                                    hook_keys(webview.upcast_ref::<gtk::Widget>(), keys_held.clone(), on_key);
                                }
                            } else {
                                hook_keys(webview.upcast_ref::<gtk::Widget>(), keys_held.clone(), on_key);
                            }
                            let held_press = keys_held.clone();
                            let swallowed = Rc::new(Cell::new(false));
                            let swallowed_up = swallowed.clone();
                            webview.connect_button_press_event(move |_, _| {
                                if covered.load(std::sync::atomic::Ordering::Relaxed) {
                                    swallowed.set(true);
                                    outside();
                                    return glib::Propagation::Stop;
                                }
                                if !held_press.replace(true) {
                                    pressed();
                                }
                                glib::Propagation::Proceed
                            });
                            webview.connect_button_release_event(move |_, _| {
                                if swallowed_up.replace(false) {
                                    return glib::Propagation::Stop;
                                }
                                glib::Propagation::Proceed
                            });
                            webview.connect_scroll_event(move |_, ev| {
                                if !ev.state().contains(gdk::ModifierType::CONTROL_MASK) {
                                    return glib::Propagation::Proceed;
                                }
                                let dy = match ev.direction() {
                                    gdk::ScrollDirection::Up => -1.0,
                                    gdk::ScrollDirection::Down => 1.0,
                                    gdk::ScrollDirection::Smooth => ev.delta().1,
                                    _ => 0.0,
                                };
                                if dy != 0.0 {
                                    let (x, y) = ev.position();
                                    zoomed(dy, x, y);
                                }
                                glib::Propagation::Stop
                            });
                            // A frame page loaded afresh before its frame was last set takes it.
                            webview.connect_load_changed(move |wv, ev| {
                                if ev == webkit2gtk::LoadEvent::Finished {
                                    OWNED.with(|o| {
                                        if let Some(owned) = o.borrow().as_ref() {
                                            let (w, sc) = owned.frame.get();
                                            let (ground, line) = owned.colors.borrow().clone();
                                            let call = format!("{};{}", super::colors_call(&ground, &line), super::frame_call(w, sc, None));
                                            wv.run_javascript(&call, None::<&gio::Cancellable>, |_| {});
                                        }
                                    });
                                }
                            });
                            OWNED.with(|o| *o.borrow_mut() = Some(Owned {
                                view,
                                rx,
                                keys_held,
                                frame: Cell::new((0.0, 1.0)),
                                colors: RefCell::new(("#e8e6e1".into(), "#d9d6cf".into())),
                                inner: RefCell::new(None),
                                site_origin: RefCell::new(super::frame_origin(&url)),
                            }));
                        }
                        Err(e) => {
                            failed(format!("build_as_child: {e}"));
                            return;
                        }
                    }
                    // Commands sent before the loop ran. A close among them ends it here:
                    // `main_quit` does nothing before `gtk::main` runs, which would then
                    // never return.
                    if !run_commands() {
                        gtk::main();
                    }
                    OWNED.with(|o| o.borrow_mut().take());
                });
            let thread = match thread {
                Ok(t) => Some(t),
                Err(e) => {
                    eprintln!("page thread: {e}");
                    None
                }
            };
            WebKit { tx, thread }
        }

        pub fn send(&self, cmd: PageCmd) {
            // Always queued on the default context, which only the page's thread runs: `invoke`
            // would run `drain` here instead when this thread could take the context.
            if self.tx.send(cmd).is_ok() {
                glib::idle_add_once(drain);
            }
        }

        /// Closes the web view and waits for its thread.
        pub fn close(mut self) {
            self.send(PageCmd::Close);
            if let Some(t) = self.thread.take() {
                let _ = t.join();
            }
        }
    }

    /// Intercepts key presses (and releases) on a GTK widget while the page does not hold keys,
    /// stopping propagation to WebKit and forwarding every key to the app as a `rune::KeyEvent`.
    /// While the page holds keys, window-wide app chords (`toolbar::window_chord`) still go to the
    /// app, are stopped at the page, and return keys to the app; every other key stays with the
    /// page.
    fn hook_keys(widget: &gtk::Widget, held: Rc<Cell<bool>>, on_key: Rc<dyn Fn(rune::KeyEvent)>) {
        let held_down = held.clone();
        widget.connect_key_press_event(move |_, ev| {
            let kev = gdk_event_key(ev);
            if held_down.get() {
                if let Some(kev) = kev.filter(crate::toolbar::window_chord) {
                    held_down.set(false);
                    on_key(kev);
                    return glib::Propagation::Stop;
                }
                return glib::Propagation::Proceed;
            }
            if let Some(kev) = kev {
                on_key(kev);
            }
            glib::Propagation::Stop
        });
        widget.connect_key_release_event(move |_, _| {
            if held.get() {
                glib::Propagation::Proceed
            } else {
                glib::Propagation::Stop
            }
        });
    }

    fn gdk_event_key(ev: &gdk::EventKey) -> Option<rune::KeyEvent> {
        let st = ev.state();
        gdk_key_to_rune(
            ev.keyval(),
            st.contains(gdk::ModifierType::SHIFT_MASK),
            st.contains(gdk::ModifierType::CONTROL_MASK),
            st.contains(gdk::ModifierType::MOD1_MASK),
            st.contains(gdk::ModifierType::SUPER_MASK),
            ev.is_modifier(),
        )
    }

    /// Translates a GDK keyval and modifier flags into a Rune `KeyEvent` (Linux convention:
    /// `cmd` follows `ctrl`, Space stays `Key::Text(" ")` even with `cmd`, and every other
    /// character with `cmd` becomes a lowercased `Key::Command`).
    pub(crate) fn gdk_key_to_rune(
        keyval: gdk::keys::Key,
        shift: bool,
        ctrl: bool,
        alt: bool,
        logo: bool,
        is_modifier: bool,
    ) -> Option<rune::KeyEvent> {
        use gdk::keys::constants as k;
        use rune::{Key, KeyEvent, Mods};
        if is_modifier {
            return None;
        }
        let mods = Mods { shift, cmd: ctrl, alt, ctrl, logo };
        let v = *keyval;
        let key = match keyval {
            k::Return | k::KP_Enter | k::ISO_Enter => Key::Enter,
            k::BackSpace => Key::Backspace,
            k::Delete | k::KP_Delete => Key::Delete,
            k::Left | k::KP_Left => Key::Left,
            k::Right | k::KP_Right => Key::Right,
            k::Up | k::KP_Up => Key::Up,
            k::Down | k::KP_Down => Key::Down,
            k::Home | k::KP_Home => Key::Home,
            k::End | k::KP_End => Key::End,
            k::Page_Up | k::KP_Page_Up => Key::PageUp,
            k::Page_Down | k::KP_Page_Down => Key::PageDown,
            k::Insert | k::KP_Insert => Key::Insert,
            k::Escape => Key::Escape,
            k::Tab | k::KP_Tab | k::ISO_Left_Tab => Key::Tab,
            k::Print | k::Sys_Req => Key::PrintScreen,
            k::Scroll_Lock => Key::ScrollLock,
            k::Pause | k::Break => Key::Pause,
            k::Menu => Key::ContextMenu,
            k::space | k::KP_Space => Key::Text(" ".into()),
            _ if (*k::F1..=*k::F24).contains(&v) => Key::Function((v - *k::F1 + 1) as u8),
            _ if (*k::KP_F1..=*k::KP_F4).contains(&v) => Key::Function((v - *k::KP_F1 + 1) as u8),
            _ => {
                let ch = match keyval {
                    _ if (*k::KP_0..=*k::KP_9).contains(&v) => Some((b'0' + (v - *k::KP_0) as u8) as char),
                    k::KP_Add => Some('+'),
                    k::KP_Subtract => Some('-'),
                    k::KP_Multiply => Some('*'),
                    k::KP_Divide => Some('/'),
                    k::KP_Decimal => Some('.'),
                    k::KP_Equal => Some('='),
                    k::KP_Separator => Some(','),
                    _ => keyval.to_unicode().filter(|c| !c.is_control()),
                }?;
                if mods.cmd && ch != ' ' {
                    Key::Command(ch.to_ascii_lowercase())
                } else {
                    Key::Text(ch.to_string())
                }
            }
        };
        Some(KeyEvent { key, mods })
    }

    /// Loads the frame page holding `url`, at the frame last set. An address with no origin
    /// (`about:blank`) is loaded as it is.
    fn load_frame(owned: &Owned, url: &str) {
        let (w, sc) = owned.frame.get();
        let (ground, line) = owned.colors.borrow().clone();
        match super::frame_origin(url) {
            Some(origin) => owned.view.webview().load_html(&super::frame_html(url, w, sc, &ground, &line), Some(&origin)),
            None => {
                let _ = owned.view.load_url(url);
            }
        }
    }

    /// Runs on the page's thread: carries out every command waiting.
    fn drain() {
        run_commands();
    }

    /// `drain`, saying whether a close was among the commands.
    fn run_commands() -> bool {
        OWNED.with(|o| {
            let mut close = false;
            if let Some(owned) = o.borrow().as_ref() {
                while let Ok(cmd) = owned.rx.try_recv() {
                    match cmd {
                        PageCmd::Bounds { x, y, w, h } => {
                            // Never hide with set_visible(false) once attached: XUnmapWindow +
                            // XMapWindow at the same size leaves WebKitGTK blank without repainting.
                            // Instead, state::page_laid_out moves the view outside the window while
                            // keeping its last size, and moves it back when the pane returns.
                            if w > 0 && h > 0 {
                                let _ = owned.view.set_bounds(Rect {
                                    position: PhysicalPosition::new(x, y).into(),
                                    size: PhysicalSize::new(w, h).into(),
                                });
                            }
                        }
                        PageCmd::Move { x, y } => {
                            let webview = owned.view.webview();
                            let scale = webview.scale_factor().max(1) as f64;
                            let lx = (x as f64 / scale).round() as i32;
                            let ly = (y as f64 / scale).round() as i32;
                            if let Some(top) = webview.toplevel().and_then(|w| w.downcast::<gtk::Window>().ok()) {
                                top.move_(lx, ly);
                                if let Some(d) = gdk::Display::default() {
                                    d.flush();
                                }
                            }
                        }
                        PageCmd::Load(url) => {
                            *owned.inner.borrow_mut() = Some(url.clone());
                            *owned.site_origin.borrow_mut() = super::frame_origin(&url);
                            load_frame(owned, &url);
                        }
                        PageCmd::MediaOff => {
                            if let Some(settings) = WebViewExt::settings(&owned.view.webview()) {
                                settings.set_enable_media(false);
                                settings.set_enable_webaudio(false);
                            }
                        }
                        PageCmd::Reload => {
                            // Not the view's own reload: the frame page's address is the site's
                            // origin, which would load the home page with no frame.
                            let url = owned.inner.borrow().clone();
                            match url {
                                Some(url) => load_frame(owned, &url),
                                None => {
                                    let _ = owned.view.reload();
                                }
                            }
                        }
                        PageCmd::Zoom(z) => {
                            let _ = owned.view.zoom(z);
                        }
                        PageCmd::Frame { width, scale, anchor } => {
                            owned.frame.set((width, scale));
                            let _ = owned.view.evaluate_script(&super::frame_call(width, scale, anchor));
                        }
                        PageCmd::Colors { ground, line } => {
                            let _ = owned.view.evaluate_script(&super::colors_call(&ground, &line));
                            *owned.colors.borrow_mut() = (ground, line);
                        }
                        PageCmd::Keys(on) => {
                            owned.keys_held.set(on);
                        }
                        PageCmd::Close => close = true,
                    }
                }
            }
            if close {
                o.borrow_mut().take();
                gtk::main_quit();
            }
            close
        })
    }

    #[cfg(test)]
    mod tests {
        use super::gdk_key_to_rune;
        use gtk::gdk::keys::{Key as GKey, constants as k};
        use rune::{Key, KeyEvent, Mods};

        #[test]
        fn translates_typing_chords_navigation_and_function_keys() {
            // Plain and shifted typing, including non-ASCII Unicode and Space.
            assert_eq!(
                gdk_key_to_rune(GKey::from_unicode('a'), false, false, false, false, false),
                Some(KeyEvent { key: Key::Text("a".into()), mods: Mods::default() }),
            );
            assert_eq!(
                gdk_key_to_rune(GKey::from_unicode('W'), true, false, false, false, false),
                Some(KeyEvent { key: Key::Text("W".into()), mods: Mods { shift: true, ..Mods::default() } }),
            );
            assert_eq!(
                gdk_key_to_rune(GKey::from_unicode('é'), false, false, false, false, false),
                Some(KeyEvent { key: Key::Text("é".into()), mods: Mods::default() }),
            );
            assert_eq!(
                gdk_key_to_rune(k::space, false, false, false, false, false),
                Some(KeyEvent { key: Key::Text(" ".into()), mods: Mods::default() }),
            );
            // Ctrl+Space stays Key::Text(" ") with cmd/ctrl set, matching Rune.
            assert_eq!(
                gdk_key_to_rune(k::space, false, true, false, false, false),
                Some(KeyEvent { key: Key::Text(" ".into()), mods: Mods { cmd: true, ctrl: true, ..Mods::default() } }),
            );
            // Command chords: Ctrl+1, Ctrl+Shift+B, Ctrl+W, Ctrl+S, Ctrl+V.
            assert_eq!(
                gdk_key_to_rune(GKey::from_unicode('1'), false, true, false, false, false),
                Some(KeyEvent { key: Key::Command('1'), mods: Mods { cmd: true, ctrl: true, ..Mods::default() } }),
            );
            assert_eq!(
                gdk_key_to_rune(GKey::from_unicode('B'), true, true, false, false, false),
                Some(KeyEvent { key: Key::Command('b'), mods: Mods { shift: true, cmd: true, ctrl: true, ..Mods::default() } }),
            );
            assert_eq!(
                gdk_key_to_rune(GKey::from_unicode('w'), false, true, false, false, false),
                Some(KeyEvent { key: Key::Command('w'), mods: Mods { cmd: true, ctrl: true, ..Mods::default() } }),
            );
            // Zoom and width chords over the page: Ctrl+Alt+=, Ctrl+Alt+-, Ctrl+Alt+0, Ctrl+Shift+M.
            assert_eq!(
                gdk_key_to_rune(GKey::from_unicode('='), false, true, true, false, false),
                Some(KeyEvent { key: Key::Command('='), mods: Mods { cmd: true, ctrl: true, alt: true, ..Mods::default() } }),
            );
            assert_eq!(
                gdk_key_to_rune(GKey::from_unicode('-'), false, true, true, false, false),
                Some(KeyEvent { key: Key::Command('-'), mods: Mods { cmd: true, ctrl: true, alt: true, ..Mods::default() } }),
            );
            assert_eq!(
                gdk_key_to_rune(GKey::from_unicode('0'), false, true, true, false, false),
                Some(KeyEvent { key: Key::Command('0'), mods: Mods { cmd: true, ctrl: true, alt: true, ..Mods::default() } }),
            );
            assert_eq!(
                gdk_key_to_rune(GKey::from_unicode('M'), true, true, false, false, false),
                Some(KeyEvent { key: Key::Command('m'), mods: Mods { shift: true, cmd: true, ctrl: true, ..Mods::default() } }),
            );
            // Named keys, Shift+Tab (ISO_Left_Tab), numpad, function keys.
            assert_eq!(
                gdk_key_to_rune(k::ISO_Left_Tab, true, false, false, false, false),
                Some(KeyEvent { key: Key::Tab, mods: Mods { shift: true, ..Mods::default() } }),
            );
            assert_eq!(
                gdk_key_to_rune(k::Return, false, true, false, false, false),
                Some(KeyEvent { key: Key::Enter, mods: Mods { cmd: true, ctrl: true, ..Mods::default() } }),
            );
            assert_eq!(
                gdk_key_to_rune(k::BackSpace, false, false, false, false, false),
                Some(KeyEvent { key: Key::Backspace, mods: Mods::default() }),
            );
            assert_eq!(
                gdk_key_to_rune(k::Left, true, false, false, false, false),
                Some(KeyEvent { key: Key::Left, mods: Mods { shift: true, ..Mods::default() } }),
            );
            assert_eq!(
                gdk_key_to_rune(k::F10, true, false, false, false, false),
                Some(KeyEvent { key: Key::Function(10), mods: Mods { shift: true, ..Mods::default() } }),
            );
            assert_eq!(
                gdk_key_to_rune(k::KP_3, false, true, false, false, false),
                Some(KeyEvent { key: Key::Command('3'), mods: Mods { cmd: true, ctrl: true, ..Mods::default() } }),
            );
            // Bare modifiers produce nothing.
            assert_eq!(gdk_key_to_rune(k::Control_L, false, true, false, false, true), None);
            assert_eq!(gdk_key_to_rune(k::Shift_L, true, false, false, false, false), None);
        }
    }
}

/// Not on Linux: the page is not attached yet (the Mac path is the next session's).
#[cfg(not(target_os = "linux"))]
pub struct Page;

#[cfg(not(target_os = "linux"))]
impl Page {
    #[allow(clippy::too_many_arguments)]
    pub fn attach(
        _parent_x11_window: u32,
        _window_scale: f64,
        _url: &str,
        _loaded: impl Fn(String) + Send + 'static,
        failed: impl FnOnce(String) + Send + 'static,
        _died: impl Fn(String) + Send + 'static,
        _pressed: impl Fn() + Send + 'static,
        _key: impl Fn(rune::KeyEvent) + Send + 'static,
        _covered: std::sync::Arc<std::sync::atomic::AtomicBool>,
        _outside: impl Fn() + Send + 'static,
        _zoomed: impl Fn(f64, f64, f64) + Send + 'static,
        _link: impl Fn(String) + Send + 'static,
        _external: impl Fn(String) + Send + 'static,
    ) -> Page {
        failed("no web view on this system yet".into());
        Page
    }
    pub fn send(&self, _cmd: PageCmd) {}
    pub fn close(self) {}
    pub fn surfaces(&self) -> Option<(&rune::NativeSurface, &rune::NativeSurface)> {
        None
    }
    pub fn input(&self, _input: crate::chromium::Input) {}
    pub fn set_view(&self, _shown: bool, _scale: f32) {}
}


#[cfg(test)]
mod frame_tests {
    use super::{LinkTarget, frame_html, frame_origin, link_target};

    #[test]
    fn a_link_in_the_page_is_the_sites_own_the_browsers_or_nothing() {
        let site = Some("http://127.0.0.1:1415/");
        assert_eq!(link_target(site, "http://127.0.0.1:1415/about/#team"), LinkTarget::Internal("/about/#team".into()));
        assert_eq!(link_target(site, "http://127.0.0.1:1415"), LinkTarget::Internal("/".into()));
        assert_eq!(link_target(site, "http://127.0.0.1:1416/events"), LinkTarget::External("http://127.0.0.1:1416/events".into()), "another port is not the site");
        assert_eq!(link_target(site, "https://dumbbunny.io"), LinkTarget::External("https://dumbbunny.io".into()));
        assert_eq!(link_target(site, "mailto:me@example.com"), LinkTarget::External("mailto:me@example.com".into()));
        for nowhere in ["tel:+15551234", "javascript:void(0)", "file:///etc/passwd", "about:blank", "https://"] {
            assert_eq!(link_target(site, nowhere), LinkTarget::Ignore, "{nowhere}");
        }
        assert_eq!(link_target(None, "http://127.0.0.1:1415/about/"), LinkTarget::External("http://127.0.0.1:1415/about/".into()), "no site page shown");
    }

    #[test]
    fn the_frame_page_is_at_the_site_origin_and_holds_its_address_as_a_string() {
        // Same origin as the site's page, so the frame page reaches its scroll.
        assert_eq!(frame_origin("http://127.0.0.1:1415/posts/long/").as_deref(), Some("http://127.0.0.1:1415/"));
        assert_eq!(frame_origin("http://127.0.0.1:1415").as_deref(), Some("http://127.0.0.1:1415/"));
        assert_eq!(frame_origin("about:blank"), None);
        // An address is a JSON string in the script: a quote in it cannot end the string.
        let html = frame_html("http://127.0.0.1:1415/a\"b</script>/", 1200.0, 0.5, "#e8e6e1ff", "#d9d6cfff");
        assert!(html.contains(r#"const src = "http://127.0.0.1:1415/a\"b\u003c/script>/";"#), "{html}");
        assert_eq!(html.matches("</script>").count(), 1, "only the script's own end");
        assert!(html.contains("let width = 1200, scale = 0.5"));
    }

    #[test]
    fn the_page_draws_at_the_app_windows_whole_scale() {
        use super::gdk_window_scale;
        // A CSS pixel is an app point: the window's scale, whatever GDK_SCALE says.
        assert_eq!(gdk_window_scale(1.0), 1);
        assert_eq!(gdk_window_scale(2.0), 2);
        // GDK takes whole scales: a fractional one rounds down, a near-whole one does not.
        assert_eq!(gdk_window_scale(1.5), 1);
        assert_eq!(gdk_window_scale(1.9999), 2);
        // Never 0 or less, which GDK would refuse.
        assert_eq!(gdk_window_scale(0.0), 1);
        assert_eq!(gdk_window_scale(f64::NAN), 1);
    }

    #[test]
    fn unit_scale_framed_sheet_skips_css_transform() {
        let html = frame_html("http://127.0.0.1:1415/", 1200.0, 1.0, "#e8e6e1ff", "#d9d6cfff");
        assert!(html.contains("if (Math.abs(scale - 1) < 1e-4)"));
        assert!(html.contains(r#"f.style.transform = "none";"#));
        assert!(html.contains("f.style.transform = `scale(${scale})`;"));
    }
}

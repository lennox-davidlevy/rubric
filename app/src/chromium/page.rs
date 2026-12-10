//! The page as an offscreen Chromium browser, drawn by Rune through a `NativeSurface` on the
//! `page` element. CEF runs its own UI thread (`multi_threaded_message_loop`): the app's commands
//! and input reach it through `post_task`, and what happens in the page comes back through
//! `AppHandle::update`, as the WebKit page's does.

use std::cell::RefCell;
use std::os::raw::{c_int, c_ulong};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

use cef::{args::Args, *};
use rune::native_surface::linux::{DRM_FORMAT_ABGR8888, DRM_FORMAT_ARGB8888, Dmabuf, import_formats, import_target};
use rune::native_surface::{ByteFrame, Format};
use rune::{AppHandle, ColorInfo, NativeSurface};

use super::Input;
use super::choice::{Fallback, MOVING_MS, NO_FRAMES_MS, Paint, REST_FPS, Sizes, Why, moving_fps, sizes};
use super::frames::{self, Frames, Surface};
use super::input::{self as keys, KeyKind};
use crate::page::{LinkTarget, PageCmd};
use crate::state::{self, State};

/// The page, for the app: commands and input go to CEF's UI thread.
pub struct Page {
    inner: Arc<Inner>,
}

/// Chromium's view and the page pane in it (`choice::sizes`).
struct View {
    /// The window's scale.
    scale: f32,
    /// The largest screen, in device pixels.
    screen: Option<[i32; 2]>,
    pane_px: [i32; 2],
    view_px: [i32; 2],
    /// In points, as Chromium has them.
    sizes: Sizes,
}

/// What the app's thread, CEF's UI and IO threads and Rune's render thread share.
struct Inner {
    app: AppHandle<State>,
    surface: NativeSurface,
    popup: NativeSurface,
    queue: Mutex<Vec<Cmd>>,
    view: Mutex<View>,
    shown: AtomicBool,
    ui: Mutex<Ui>,
    /// The frame page, served at `<origin>.rubric/frame` (CEF's IO thread reads it).
    body: Mutex<Option<(String, Arc<Vec<u8>>)>>,
    paint: Mutex<Fallback>,
    frames: Mutex<Option<Frames>>,
    /// A frame Rune could not show, said on its render thread.
    unshown: Mutex<Option<String>>,
    frame_ids: AtomicU64,
    /// The address the frame said it loaded last.
    loaded: Mutex<Option<String>>,
    /// Chromium's frame rate while the page moves, from the screens' refresh rate.
    moving_fps: i32,
    /// When the writer last scrolled, dragged, typed in or resized the page, and Chromium's frame
    /// rate now (`REST_FPS`, or `moving_fps` while moving).
    last_moved: Mutex<Instant>,
    fps: std::sync::atomic::AtomicI32,
    stats: Stats,
    began: Instant,
    /// Set by `on_before_close` when the browser closes for good.
    closed: (Mutex<bool>, Condvar),
}

/// State only CEF's UI thread changes, behind a lock for the IO thread's reads.
#[derive(Default)]
struct Ui {
    /// The frame's width and scale last set, for a frame page loaded afresh.
    frame: (f32, f32),
    /// The pane and the view in points last set, likewise.
    pane: Option<([i32; 2], [i32; 2])>,
    colors: (String, String),
    /// The address the frame holds: the one last loaded in it, else the one asked for.
    inner: Option<String>,
    /// The site's origin while the frame holds one of its pages.
    origin: Option<String>,
    zoom: f64,
    media_off: bool,
    /// The browser was made with media off.
    browser_media_off: bool,
    /// Closing the browser to make it again (media off, or CPU frames), not for good.
    remaking: bool,
    closing: bool,
    focused: bool,
    hidden: bool,
    loads: u64,
    /// The wheel's movement not yet sent, under a pixel.
    wheel: [f32; 2],
}

#[derive(Default)]
struct Stats {
    accelerated: AtomicU64,
    copied: AtomicU64,
    cpu: AtomicU64,
    errors: AtomicU64,
    copy_us: AtomicU64,
    copy_max_us: AtomicU64,
    /// Wheel events from a mouse wheel and from a touchpad.
    wheel_notches: AtomicU64,
    wheel_precise: AtomicU64,
    /// Frames while the page is moving (each within `MOVING` of the one before), the time between
    /// them, the longest such gap, and how many were longer than a 60 Hz frame.
    moving_frames: AtomicU64,
    moving_us: AtomicU64,
    gap_max_us: AtomicU64,
    slow_gaps: AtomicU64,
    last_frame: Mutex<Option<Instant>>,
}

/// A gap between frames shorter than this is the page moving; longer, it was still.
const MOVING: Duration = Duration::from_millis(250);
/// A gap longer than this missed a frame of a 60 Hz display.
const SLOW_GAP_US: u64 = 25_000;

impl Stats {
    fn frame(&self) {
        let now = Instant::now();
        let Some(last) = lock(&self.last_frame).replace(now) else { return };
        let gap = now - last;
        if gap >= MOVING {
            return;
        }
        let us = gap.as_micros() as u64;
        self.moving_frames.fetch_add(1, Ordering::Relaxed);
        self.moving_us.fetch_add(us, Ordering::Relaxed);
        self.gap_max_us.fetch_max(us, Ordering::Relaxed);
        if us > SLOW_GAP_US {
            self.slow_gaps.fetch_add(1, Ordering::Relaxed);
        }
    }
}

enum Cmd {
    Page(PageCmd),
    Input(Input),
    Resized,
    Hidden(bool),
    ScreenChanged,
    Remake,
    CheckFrames,
    /// Chromium's frame rate.
    Rate(i32),
    /// The pane and the view, for the frame page.
    Pane(Sizes),
}

/// Back to `REST_FPS` once `MOVING_MS` passed with no move, checked `after_ms` from now.
fn settle_later(inner: &Arc<Inner>, after_ms: u64) {
    let mut task = Run::new(inner.clone(), Arc::new(|inner: &Arc<Inner>| {
        let since = lock(&inner.last_moved).elapsed().as_millis() as u64;
        if since < MOVING_MS {
            return settle_later(inner, MOVING_MS - since);
        }
        if inner.fps.swap(REST_FPS, Ordering::AcqRel) != REST_FPS {
            post(inner, Cmd::Rate(REST_FPS));
        }
    }));
    post_delayed_task(ThreadId::UI, Some(&mut task), after_ms as i64);
}

thread_local! {
    /// The browser, on CEF's UI thread.
    static BROWSER: RefCell<Option<Browser>> = const { RefCell::new(None) };
}

static INNER: OnceLock<Arc<Inner>> = OnceLock::new();
static PROFILE: OnceLock<std::path::PathBuf> = OnceLock::new();

/// Where CEF's resources are: `CEF_PATH` now, else where it was at build time, else beside the app.
fn cef_dir() -> Option<std::path::PathBuf> {
    let beside = std::env::current_exe().ok().and_then(|e| e.parent().map(|p| p.to_path_buf()));
    std::env::var_os("CEF_PATH")
        .filter(|v| !v.is_empty())
        .map(Into::into)
        .or_else(|| option_env!("CEF_PATH").map(Into::into))
        .or(beside)
        .filter(|d: &std::path::PathBuf| d.join("icudtl.dat").is_file())
}

/// Starts CEF and the page's browser. On the main thread, once the window exists.
pub fn attach(app: AppHandle<State>, window_scale: f64, begun: Instant) -> Result<Page, String> {
    if INNER.get().is_some() {
        return Err("Chromium is started once per run".into());
    }
    if std::thread::current().name() != Some("main") {
        eprintln!("page: CEF started off the main thread");
    }
    let cef = cef_dir().ok_or("no CEF (set CEF_PATH)")?;
    // Beside the app, or a folder up from a test binary in `target/debug/deps`.
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let helper = exe
        .ancestors()
        .skip(1)
        .take(2)
        .map(|d| d.join("rubric-page-helper"))
        .find(|h| h.is_file())
        .ok_or("no rubric-page-helper beside the app (cargo build -p rubric-page-helper)")?;
    let runtime = super::profile::runtime_dir();
    super::profile::sweep(&runtime, super::profile::alive);
    let profile = super::profile::folder(&runtime, std::process::id());
    std::fs::create_dir_all(&profile).map_err(|e| format!("{}: {e}", profile.display()))?;
    let _ = PROFILE.set(profile.clone());

    let node = import_target().and_then(|t| t.render_node);
    let driver = node.as_deref().and_then(|n| super::choice::driver_of(std::path::Path::new("/sys"), n));
    let overridden = std::env::var("RUBRIC_PAGE_SWITCHES").ok();
    let switches = super::choice::switches(driver.as_deref(), overridden.as_deref());
    eprintln!("page: Chromium on {} ({}), switches {switches:?}", node.as_deref().unwrap_or("no render node"), driver.as_deref().unwrap_or("unknown driver"));

    let _ = api_hash(sys::CEF_API_VERSION_LAST, 0);
    let args = Args::new();
    let mut cef_app = AppBuilder::new(Arc::new(switches));
    let path = |p: &std::path::Path| CefString::from(p.to_string_lossy().as_ref());
    let settings = Settings {
        windowless_rendering_enabled: 1,
        multi_threaded_message_loop: 1,
        no_sandbox: 1,
        command_line_args_disabled: 1,
        browser_subprocess_path: path(&helper),
        resources_dir_path: path(&cef),
        locales_dir_path: path(&cef.join("locales")),
        root_cache_path: path(&profile),
        log_file: path(&profile.join("chromium.log")),
        log_severity: LogSeverity::WARNING,
        ..Default::default()
    };
    if initialize(Some(args.as_main_args()), Some(&settings), Some(&mut cef_app), std::ptr::null_mut()) != 1 {
        return Err("CEF did not start".into());
    }

    let (hz, screen) = screens();
    let moving_fps = moving_fps(hz.unwrap_or(60.0));
    eprintln!("page: screens up to {} Hz and {:?} px, {moving_fps} fps while moving", hz.map_or("unknown".into(), |h| format!("{h:.0}")), screen);
    let surface = NativeSurface::new();
    let popup = NativeSurface::new();
    let wake = super::waker().unwrap_or_else(|| {
        let h = app.clone();
        Arc::new(move || h.wake())
    });
    surface.set_waker(wake.clone());
    popup.set_waker(wake);
    let scale = if window_scale.is_finite() && window_scale > 0.0 { window_scale as f32 } else { 1.0 };
    let inner = Arc::new(Inner {
        app,
        surface,
        popup,
        queue: Mutex::new(Vec::new()),
        view: Mutex::new(View { scale, screen, pane_px: [1, 1], view_px: [1, 1], sizes: Sizes::default() }),
        shown: AtomicBool::new(true),
        ui: Mutex::new(Ui { frame: (0.0, 1.0), colors: ("#e8e6e1".into(), "#d9d6cf".into()), zoom: 1.0, ..Ui::default() }),
        body: Mutex::new(None),
        paint: Mutex::new(Fallback::new(Paint::Shared)),
        frames: Mutex::new(None),
        unshown: Mutex::new(None),
        frame_ids: AtomicU64::new(1),
        loaded: Mutex::new(None),
        moving_fps,
        last_moved: Mutex::new(Instant::now()),
        fps: std::sync::atomic::AtomicI32::new(REST_FPS),
        stats: Stats::default(),
        began: begun,
        closed: (Mutex::new(false), Condvar::new()),
    });
    let _ = INNER.set(inner.clone());
    if std::env::var("RUBRIC_PAGE_STATS").is_ok_and(|v| v == "1") {
        stats_thread(inner.clone());
    }
    create_browser(&inner);
    Ok(Page { inner })
}

/// The highest refresh rate among the screens in use, from X's RandR: the page may be on any.
/// The fastest screen's refresh rate and the largest screen's size in device pixels.
fn screens() -> (Option<f32>, Option<[i32; 2]>) {
    screens_of().unwrap_or((None, None))
}

fn screens_of() -> Option<(Option<f32>, Option<[i32; 2]>)> {
    use x11rb::connection::Connection;
    use x11rb::protocol::randr::ConnectionExt;
    let (conn, screen) = x11rb::connect(None).ok()?;
    let root = conn.setup().roots.get(screen)?.root;
    let res = conn.randr_get_screen_resources_current(root).ok()?.reply().ok()?;
    let mut best: Option<f32> = None;
    let mut size: Option<[i32; 2]> = None;
    for crtc in &res.crtcs {
        let Some(info) = conn.randr_get_crtc_info(*crtc, res.config_timestamp).ok().and_then(|c| c.reply().ok()) else { continue };
        let Some(mode) = res.modes.iter().find(|m| m.id == info.mode) else { continue };
        if info.mode != 0 {
            let [w, h] = size.unwrap_or([0, 0]);
            size = Some([w.max(info.width as i32), h.max(info.height as i32)]);
        }
        let dots = mode.htotal as f32 * mode.vtotal as f32;
        if info.mode != 0 && dots > 0.0 {
            let hz = mode.dot_clock as f32 / dots;
            best = Some(best.map_or(hz, |b| b.max(hz)));
        }
    }
    Some((best, size))
}

/// Ends CEF once the page is closed, and removes this run's profile folder. Once per run.
pub fn shutdown() {
    static DONE: AtomicBool = AtomicBool::new(false);
    if INNER.get().is_none() || DONE.swap(true, Ordering::AcqRel) {
        return;
    }
    cef::shutdown();
    if let Some(p) = PROFILE.get() {
        let _ = std::fs::remove_dir_all(p);
    }
}

fn create_browser(inner: &Arc<Inner>) {
    let paint = lock(&inner.paint).paint();
    let window_info = WindowInfo {
        windowless_rendering_enabled: 1,
        shared_texture_enabled: (paint == Paint::Shared) as c_int,
        ..Default::default()
    };
    let settings = BrowserSettings { windowless_frame_rate: inner.fps.load(Ordering::Relaxed), ..Default::default() };
    let mut client = ClientBuilder::new(
        RenderBuilder::new(inner.clone()),
        LoadBuilder::new(inner.clone()),
        LifeBuilder::new(inner.clone()),
        DisplayBuilder::new(inner.clone()),
        RequestsBuilder::new(inner.clone()),
        MenuBuilder::new(inner.clone()),
    );
    let made = browser_host_create_browser(Some(&window_info), Some(&mut client), Some(&"about:blank".into()), Some(&settings), None, None);
    if made != 1 {
        eprintln!("page: Chromium made no browser");
    }
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn now_ms(inner: &Inner) -> u64 {
    inner.began.elapsed().as_millis() as u64
}

impl Page {
    pub fn send(&self, cmd: PageCmd) {
        let inner = &self.inner;
        match &cmd {
            PageCmd::Bounds { w, h, .. } => {
                if *w > 0 && *h > 0 {
                    lock(&inner.view).pane_px = [*w as i32, *h as i32];
                    self.fit();
                }
            }
            // The element moves itself; the view keeps its place in it.
            PageCmd::Move { .. } => {}
            PageCmd::Close => self.close_now(),
            _ => post(inner, Cmd::Page(cmd)),
        }
    }

    pub fn input(&self, input: Input) {
        if matches!(input, Input::Wheel { .. } | Input::Button { .. } | Input::Move { pressed: true, .. } | Input::Key(..)) {
            self.moved();
        }
        post(&self.inner, Cmd::Input(input));
    }

    /// The page is moving: Chromium paints at `moving_fps` until `MOVING_MS` after the last move.
    fn moved(&self) {
        let inner = &self.inner;
        *lock(&inner.last_moved) = Instant::now();
        let fast = inner.moving_fps;
        if inner.fps.swap(fast, Ordering::AcqRel) == REST_FPS {
            post(inner, Cmd::Rate(fast));
            settle_later(inner, MOVING_MS);
        }
    }

    /// The view is drawn (`shown`) at the window's `scale`: Chromium stops painting while it is
    /// not, and paints anew at a new scale.
    pub fn set_view(&self, shown: bool, scale: f32) {
        let inner = &self.inner;
        if inner.shown.swap(shown, Ordering::AcqRel) != shown {
            post(inner, Cmd::Hidden(!shown));
        }
        if scale.is_finite() && scale > 0.0 {
            let mut view = lock(&inner.view);
            if (view.scale - scale).abs() > 1e-4 {
                view.scale = scale;
                drop(view);
                post(inner, Cmd::ScreenChanged);
                self.fit();
            }
        }
    }

    /// Fits the view and the pane to the pane's size: the view grows only past the screen, and
    /// the frame page is laid out at the pane's size inside it.
    fn fit(&self) {
        let inner = &self.inner;
        let mut view = lock(&inner.view);
        let (view_px, now) = sizes(view.view_px, view.pane_px, view.screen, view.scale.max(0.01));
        let was = std::mem::replace(&mut view.sizes, now);
        view.view_px = view_px;
        drop(view);
        if now == was {
            return;
        }
        self.moved();
        if now.view != was.view {
            post(inner, Cmd::Resized);
        }
        lock(&inner.ui).pane = Some((now.pane, now.view));
        post(inner, Cmd::Pane(now));
    }

    /// The address the frame said it loaded last.
    pub fn loaded(&self) -> Option<String> {
        lock(&self.inner.loaded).clone()
    }

    /// Whether the page draws through CPU frames, from the start or after falling back.
    pub fn cpu_frames(&self) -> bool {
        lock(&self.inner.paint).paint() == Paint::Bytes
    }

    /// The page's surface and the open `<select>`'s.
    pub fn surfaces(&self) -> (&NativeSurface, &NativeSurface) {
        (&self.inner.surface, &self.inner.popup)
    }

    pub fn close(self) {
        self.close_now();
    }

    fn close_now(&self) {
        let inner = &self.inner;
        {
            let mut ui = lock(&inner.ui);
            if ui.closing {
                return;
            }
            ui.closing = true;
        }
        let mut task = Run::new(inner.clone(), Arc::new(|inner: &Arc<Inner>| {
            let host = BROWSER.with_borrow(|b| b.as_ref().and_then(|b| b.host()));
            match host {
                Some(host) => host.close_browser(1),
                None => {
                    *lock(&inner.closed.0) = true;
                    inner.closed.1.notify_all();
                }
            }
        }));
        post_task(ThreadId::UI, Some(&mut task));
        let (done, cv) = &inner.closed;
        let guard = lock(done);
        let _ = cv.wait_timeout_while(guard, Duration::from_secs(3), |d| !*d);
    }
}

fn post(inner: &Arc<Inner>, cmd: Cmd) {
    lock(&inner.queue).push(cmd);
    let mut task = PumpBuilder::new(inner.clone());
    post_task(ThreadId::UI, Some(&mut task));
}

/// A closure on CEF's UI thread.
type Job = Arc<dyn Fn(&Arc<Inner>) + Send + Sync>;

wrap_task! {
    struct Run {
        inner: Arc<Inner>,
        job: Job,
    }

    impl Task {
        fn execute(&self) {
            (self.job)(&self.inner);
        }
    }
}

wrap_task! {
    struct PumpBuilder {
        inner: Arc<Inner>,
    }

    impl Task {
        fn execute(&self) {
            pump(&self.inner);
        }
    }
}

/// Runs every command waiting, on CEF's UI thread. With no browser yet, they wait for it.
fn pump(inner: &Arc<Inner>) {
    let Some(host) = BROWSER.with_borrow(|b| b.as_ref().and_then(|b| b.host())) else { return };
    let cmds = std::mem::take(&mut *lock(&inner.queue));
    for cmd in cmds {
        apply(inner, &host, cmd);
    }
}

fn main_frame() -> Option<Frame> {
    BROWSER.with_borrow(|b| b.as_ref().and_then(|b| b.main_frame()))
}

fn run_script(code: &str) {
    if let Some(frame) = main_frame() {
        frame.execute_java_script(Some(&code.into()), None, 0);
    }
}

fn apply(inner: &Arc<Inner>, host: &BrowserHost, cmd: Cmd) {
    match cmd {
        Cmd::Resized => host.was_resized(),
        Cmd::Hidden(hidden) => {
            lock(&inner.ui).hidden = hidden;
            host.was_hidden(hidden as c_int);
        }
        Cmd::ScreenChanged => {
            host.notify_screen_info_changed();
            host.was_resized();
        }
        Cmd::Remake => remake(inner),
        Cmd::CheckFrames => {
            let why = lock(&inner.paint).check(now_ms(inner));
            if let Some(why) = why {
                fall_back(inner, why);
            }
        }
        Cmd::Input(input) => send_input(inner, host, input),
        Cmd::Rate(fps) => host.set_windowless_frame_rate(fps),
        Cmd::Pane(sizes) => run_script(&crate::page::size_call(sizes.pane, sizes.view)),
        Cmd::Page(cmd) => match cmd {
            PageCmd::Load(url) => {
                let remade = {
                    let mut ui = lock(&inner.ui);
                    ui.inner = Some(url.clone());
                    ui.origin = crate::page::frame_origin(&url);
                    ui.media_off != ui.browser_media_off
                };
                if remade {
                    remake(inner);
                } else {
                    load_frame(inner, &url);
                }
            }
            PageCmd::MediaOff => lock(&inner.ui).media_off = true,
            PageCmd::Reload => {
                let (url, remade) = {
                    let ui = lock(&inner.ui);
                    (ui.inner.clone(), ui.media_off != ui.browser_media_off)
                };
                if remade {
                    remake(inner);
                } else if let Some(url) = url {
                    load_frame(inner, &url);
                } else {
                    let browser = BROWSER.with_borrow(|b| b.clone());
                    if let Some(b) = browser {
                        b.reload();
                    }
                }
            }
            PageCmd::Zoom(z) => {
                lock(&inner.ui).zoom = z;
                if z > 0.0 {
                    host.set_zoom_level(z.ln() / 1.2f64.ln());
                }
            }
            PageCmd::Frame { width, scale, anchor } => {
                lock(&inner.ui).frame = (width, scale);
                run_script(&crate::page::frame_call(width, scale, anchor));
            }
            PageCmd::Colors { ground, line } => {
                run_script(&crate::page::colors_call(&ground, &line));
                lock(&inner.ui).colors = (ground, line);
            }
            PageCmd::Keys(on) => {
                lock(&inner.ui).focused = on;
                host.set_focus(on as c_int);
            }
            PageCmd::Bounds { .. } | PageCmd::Move { .. } | PageCmd::Close => {}
        },
    }
}

/// Loads the frame page holding `url`, at the frame last set: served on the site's own origin,
/// so its script reaches the frame's scroll. An address with no origin is loaded as it is.
fn load_frame(inner: &Arc<Inner>, url: &str) {
    let Some(frame) = main_frame() else { return };
    let Some(origin) = crate::page::frame_origin(url) else {
        frame.load_url(Some(&url.into()));
        return;
    };
    let address = {
        let mut ui = lock(&inner.ui);
        ui.loads += 1;
        let (w, sc) = ui.frame;
        let html = crate::page::frame_html_for(url, w, sc, &ui.colors.0, &ui.colors.1, ui.media_off, ui.pane);
        *lock(&inner.body) = Some((origin.clone(), Arc::new(html.into_bytes())));
        format!("{origin}{}?{}", FRAME_PATH.trim_start_matches('/'), ui.loads)
    };
    frame.load_url(Some(&address.as_str().into()));
}

/// Where the frame page is served on the site's origin.
const FRAME_PATH: &str = "/.rubric/frame";

/// The browser goes and a new one comes, for media off or CPU frames; it loads the frame's address.
fn remake(inner: &Arc<Inner>) {
    {
        let mut ui = lock(&inner.ui);
        if ui.remaking || ui.closing {
            return;
        }
        ui.remaking = true;
    }
    // `close_browser` may call `on_before_close` before it returns, so the borrow ends first.
    let host = BROWSER.with_borrow(|b| b.as_ref().and_then(|b| b.host()));
    if let Some(host) = host {
        host.close_browser(1);
    } else {
        lock(&inner.ui).remaking = false;
        create_browser(inner);
    }
}

/// Shared frames failed for `why`: said once, and the browser is made again with CPU frames.
fn fall_back(inner: &Arc<Inner>, why: Why) {
    eprintln!("page: CPU frames ({})", match &why {
        Why::NoFrames => format!("no shared frame within {NO_FRAMES_MS} ms"),
        Why::Format { fourcc, modifier } => format!("format {fourcc:#x} modifier {modifier:#x} not imported"),
        Why::Import(e) => format!("import: {e}"),
        Why::Push(e) => format!("push: {e}"),
    });
    lock(&inner.paint).fail(why);
    post(inner, Cmd::Remake);
}

fn send_input(inner: &Arc<Inner>, host: &BrowserHost, input: Input) {
    let at = |x: f32, y: f32, mods: u32| MouseEvent { x: x.round() as c_int, y: y.round() as c_int, modifiers: mods };
    match input {
        Input::Move { x, y, mods, pressed } => {
            let held = if pressed { keys::LEFT_MOUSE } else { 0 };
            host.send_mouse_move_event(Some(&at(x, y, keys::flags(mods) | held)), 0);
        }
        Input::Leave => host.send_mouse_move_event(Some(&at(0.0, 0.0, 0)), 1),
        Input::Button { x, y, button, up, clicks, mods } => {
            let (kind, flag) = match button {
                rune::PointerButton::Secondary => (MouseButtonType::RIGHT, keys::RIGHT_MOUSE),
                rune::PointerButton::Middle => (MouseButtonType::MIDDLE, keys::MIDDLE_MOUSE),
                _ => (MouseButtonType::LEFT, keys::LEFT_MOUSE),
            };
            let held = if up { 0 } else { flag };
            host.send_mouse_click_event(Some(&at(x, y, keys::flags(mods) | held)), kind, up as c_int, clicks.max(1) as c_int);
        }
        Input::Wheel { x, y, dx, dy, mods, precise } => {
            let count = if precise { &inner.stats.wheel_precise } else { &inner.stats.wheel_notches };
            count.fetch_add(1, Ordering::Relaxed);
            let [sx, sy] = keys::wheel_steps(&mut lock(&inner.ui).wheel, dx, dy);
            if sx != 0 || sy != 0 {
                host.send_mouse_wheel_event(Some(&at(x, y, keys::flags(mods))), sx, sy);
            }
        }
        Input::Key(ev, down) => {
            for k in keys::key_events(&ev, down) {
                let kind = match k.kind {
                    KeyKind::RawDown => KeyEventType::RAWKEYDOWN,
                    KeyKind::Up => KeyEventType::KEYUP,
                    KeyKind::Char => KeyEventType::CHAR,
                };
                let event = cef::KeyEvent {
                    type_: kind,
                    modifiers: k.mods,
                    windows_key_code: k.code,
                    character: k.ch,
                    unmodified_character: k.ch,
                    ..Default::default()
                };
                host.send_key_event(Some(&event));
            }
        }
        Input::Compose(text, selection) => {
            if text.is_empty() {
                host.ime_cancel_composition();
                return;
            }
            let units = text.encode_utf16().count() as u32;
            let underline = CompositionUnderline {
                range: cef::Range { from: 0, to: units },
                color: 0xFF00_0000,
                ..Default::default()
            };
            let none = cef::Range { from: u32::MAX, to: u32::MAX };
            let (from, to) = selection.unwrap_or((units, units));
            host.ime_set_composition(Some(&text.as_str().into()), Some(&[underline]), Some(&none), Some(&cef::Range { from, to }));
        }
        Input::Commit(text) => {
            let none = cef::Range { from: u32::MAX, to: u32::MAX };
            host.ime_commit_text(Some(&text.as_str().into()), Some(&none), 0);
        }
        Input::Focus(on) => {
            lock(&inner.ui).focused = on;
            host.set_focus(on as c_int);
        }
    }
}

// ---------------------------------------------------------------- frames

fn fourcc_of(info: &AcceleratedPaintInfo) -> u32 {
    let raw: cef::sys::cef_color_type_t = *info.format.as_ref();
    if raw == cef::sys::cef_color_type_t::CEF_COLOR_TYPE_RGBA_8888 { DRM_FORMAT_ABGR8888 } else { DRM_FORMAT_ARGB8888 }
}

fn accelerated(inner: &Arc<Inner>, surface: Surface, info: &AcceleratedPaintInfo) {
    inner.stats.accelerated.fetch_add(1, Ordering::Relaxed);
    if surface == Surface::View {
        inner.stats.frame();
    }
    let count = info.plane_count.clamp(0, 4) as usize;
    if count == 0 || lock(&inner.paint).paint() != Paint::Shared {
        return;
    }
    if let Some(e) = lock(&inner.unshown).take() {
        return fall_back(inner, Why::Push(e));
    }
    let fourcc = fourcc_of(info);
    let importable = import_formats();
    let why = lock(&inner.paint).frame(fourcc, info.modifier, &importable);
    if let Some(why) = why {
        return fall_back(inner, why);
    }
    let shared = frames::Shared {
        planes: info.planes[..count].iter().map(|p| frames::Plane { fd: p.fd, offset: p.offset as u32, stride: p.stride }).collect(),
        fourcc,
        modifier: info.modifier,
        size: [info.extra.coded_size.width.max(1) as u32, info.extra.coded_size.height.max(1) as u32],
    };
    let begun = Instant::now();
    let copied = {
        let mut frames = lock(&inner.frames);
        if frames.is_none() {
            let made = match import_target().and_then(|t| t.render_node) {
                Some(node) => Frames::new(&node),
                None => Err("no render node to copy on".into()),
            };
            match made {
                Ok(f) => *frames = Some(f),
                Err(e) => {
                    drop(frames);
                    return fall_back(inner, Why::Import(e));
                }
            }
        }
        frames.as_mut().map(|f| f.copy(surface, &shared, &importable)).unwrap_or(Ok(None))
    };
    let us = begun.elapsed().as_micros() as u64;
    match copied {
        Ok(Some((buffer, release))) => {
            inner.stats.copied.fetch_add(1, Ordering::Relaxed);
            inner.stats.copy_us.fetch_add(us, Ordering::Relaxed);
            inner.stats.copy_max_us.fetch_max(us, Ordering::Relaxed);
            let back = inner.clone();
            let frame = Dmabuf::new(buffer).on_read(move |read| {
                let _free = release;
                if let Err(e) = read {
                    back.stats.errors.fetch_add(1, Ordering::Relaxed);
                    lock(&back.unshown).get_or_insert(e);
                }
            });
            let target = if surface == Surface::Popup { &inner.popup } else { &inner.surface };
            if let Err(e) = target.push_dmabuf(frame, inner.frame_ids.fetch_add(1, Ordering::Relaxed)) {
                fall_back(inner, Why::Push(e));
            }
        }
        Ok(None) => {}
        Err(e) => fall_back(inner, Why::Import(e)),
    }
}

fn painted(inner: &Arc<Inner>, surface: Surface, buffer: *const u8, width: c_int, height: c_int) {
    if buffer.is_null() || width <= 0 || height <= 0 {
        return;
    }
    inner.stats.cpu.fetch_add(1, Ordering::Relaxed);
    if surface == Surface::View {
        inner.stats.frame();
    }
    let len = width as usize * height as usize * 4;
    // SAFETY: CEF passes a BGRA buffer of width * height pixels, valid for this callback.
    let bytes = unsafe { std::slice::from_raw_parts(buffer, len) }.to_vec();
    let frame = ByteFrame { width: width as u32, height: height as u32, format: Format::Bgra, color: ColorInfo::default(), planes: [bytes, Vec::new()] };
    let target = if surface == Surface::Popup { &inner.popup } else { &inner.surface };
    if target.push_bytes(frame, inner.frame_ids.fetch_add(1, Ordering::Relaxed)).is_err() {
        inner.stats.errors.fetch_add(1, Ordering::Relaxed);
    }
}

fn stats_thread(inner: Arc<Inner>) {
    let _ = std::thread::Builder::new().name("page-stats".into()).spawn(move || {
        let s = &inner.stats;
        let (mut a0, mut c0, mut p0, mut us0) = (0, 0, 0, 0);
        let take = |a: &AtomicU64| a.swap(0, Ordering::Relaxed);
        loop {
            std::thread::sleep(Duration::from_secs(5));
            let (a, c, p, us) = (s.accelerated.load(Ordering::Relaxed), s.copied.load(Ordering::Relaxed), s.cpu.load(Ordering::Relaxed), s.copy_us.load(Ordering::Relaxed));
            let (imports, dropped) = lock(&inner.frames).as_ref().map_or((0, 0), |f| f.counts(Surface::View));
            let copies = c - c0;
            eprintln!(
                "page stats: {:?} at {} fps, shared/s {:.1} copied/s {:.1} cpu/s {:.1} copy avg {} us max {} us imports {imports} dropped {dropped} errors {} {:?}",
                lock(&inner.paint).paint(),
                inner.fps.load(Ordering::Relaxed),
                (a - a0) as f64 / 5.0,
                copies as f64 / 5.0,
                (p - p0) as f64 / 5.0,
                (us - us0).checked_div(copies).unwrap_or(0),
                s.copy_max_us.swap(0, Ordering::Relaxed),
                s.errors.load(Ordering::Relaxed),
                lock(&inner.view).sizes,
            );
            (a0, c0, p0, us0) = (a, c, p, us);
            let (frames, moving_us) = (take(&s.moving_frames), take(&s.moving_us));
            if frames > 0 || s.wheel_notches.load(Ordering::Relaxed) + s.wheel_precise.load(Ordering::Relaxed) > 0 {
                eprintln!(
                    "page moving: {frames} frames in {} ms = {:.0}/s, longest gap {} ms, gaps over 25 ms {}, wheel events: mouse {} touchpad {}",
                    moving_us / 1000,
                    frames as f64 * 1e6 / moving_us.max(1) as f64,
                    take(&s.gap_max_us) / 1000,
                    take(&s.slow_gaps),
                    take(&s.wheel_notches),
                    take(&s.wheel_precise),
                );
            }
        }
    });
}

// ---------------------------------------------------------------- CEF handlers

wrap_render_handler! {
    struct RenderBuilder {
        inner: Arc<Inner>,
    }

    impl RenderHandler {
        fn view_rect(&self, _browser: Option<&mut Browser>, rect: Option<&mut Rect>) {
            if let Some(rect) = rect {
                let [w, h] = lock(&self.inner.view).sizes.view;
                rect.x = 0;
                rect.y = 0;
                rect.width = w.max(1);
                rect.height = h.max(1);
            }
        }

        fn screen_info(&self, _browser: Option<&mut Browser>, screen_info: Option<&mut ScreenInfo>) -> c_int {
            let Some(info) = screen_info else { return 0 };
            let (view, scale) = { let v = lock(&self.inner.view); (v.sizes.view, v.scale) };
            let [w, h] = view;
            info.device_scale_factor = scale;
            info.rect = Rect { x: 0, y: 0, width: w, height: h };
            info.available_rect = info.rect.clone();
            1
        }

        fn on_popup_show(&self, _browser: Option<&mut Browser>, show: c_int) {
            if show == 0 {
                self.inner.popup.clear();
                self.inner.app.update_if(|s, _| s.page_popup.take().is_some());
            }
        }

        fn on_popup_size(&self, _browser: Option<&mut Browser>, rect: Option<&Rect>) {
            let Some(r) = rect else { return };
            let at = [r.x as f32, r.y as f32, r.width as f32, r.height as f32];
            self.inner.app.update_if(move |s, _| s.page_popup.replace(at) != Some(at));
        }

        fn on_paint(
            &self,
            _browser: Option<&mut Browser>,
            type_: PaintElementType,
            _dirty_rects: Option<&[Rect]>,
            buffer: *const u8,
            width: c_int,
            height: c_int,
        ) {
            let surface = if type_ == PaintElementType::POPUP { Surface::Popup } else { Surface::View };
            painted(&self.inner, surface, buffer, width, height);
        }

        fn on_accelerated_paint(
            &self,
            _browser: Option<&mut Browser>,
            type_: PaintElementType,
            _dirty_rects: Option<&[Rect]>,
            info: Option<&AcceleratedPaintInfo>,
        ) {
            let surface = if type_ == PaintElementType::POPUP { Surface::Popup } else { Surface::View };
            if let Some(info) = info {
                accelerated(&self.inner, surface, info);
            }
        }

        fn on_ime_composition_range_changed(&self, _browser: Option<&mut Browser>, _selected_range: Option<&cef::Range>, character_bounds: Option<&[Rect]>) {
            let Some(r) = character_bounds.and_then(|b| b.last()) else { return };
            let at = [r.x as f32 + r.width as f32, r.y as f32, 1.0, r.height.max(1) as f32];
            self.inner.app.update_if(move |s, _| s.page_ime.replace(at) != Some(at));
        }
    }
}

wrap_load_handler! {
    struct LoadBuilder {
        inner: Arc<Inner>,
    }

    impl LoadHandler {
        fn on_load_end(&self, _browser: Option<&mut Browser>, frame: Option<&mut Frame>, _http_status_code: c_int) {
            let Some(frame) = frame else { return };
            if frame.is_main() == 0 {
                return;
            }
            // A frame page loaded afresh before its frame was last set takes it.
            let call = {
                let ui = lock(&self.inner.ui);
                format!("{};{}", crate::page::colors_call(&ui.colors.0, &ui.colors.1), crate::page::frame_call(ui.frame.0, ui.frame.1, None))
            };
            frame.execute_java_script(Some(&call.as_str().into()), None, 0);
            let url = CefString::from(&frame.url()).to_string();
            if url.starts_with("http") {
                let mut paint = lock(&self.inner.paint);
                if paint.paint() == Paint::Shared {
                    paint.loaded(now_ms(&self.inner));
                    drop(paint);
                    let inner = self.inner.clone();
                    let mut task = Run::new(inner, Arc::new(|inner: &Arc<Inner>| post(inner, Cmd::CheckFrames)));
                    post_delayed_task(ThreadId::UI, Some(&mut task), NO_FRAMES_MS as i64 + 50);
                }
            }
        }
    }
}

wrap_life_span_handler! {
    struct LifeBuilder {
        inner: Arc<Inner>,
    }

    impl LifeSpanHandler {
        fn on_after_created(&self, browser: Option<&mut Browser>) {
            BROWSER.with_borrow_mut(|b| *b = browser.map(|b| b.clone()));
            let Some(host) = BROWSER.with_borrow(|b| b.as_ref().and_then(|b| b.host())) else { return };
            let (zoom, media_off, inner_url, hidden, focused) = {
                let mut ui = lock(&self.inner.ui);
                ui.browser_media_off = ui.media_off;
                (ui.zoom, ui.media_off, ui.inner.clone(), ui.hidden, ui.focused)
            };
            if media_off {
                host.set_audio_muted(1);
            }
            if (zoom - 1.0).abs() > 1e-4 && zoom > 0.0 {
                host.set_zoom_level(zoom.ln() / 1.2f64.ln());
            }
            if hidden {
                host.was_hidden(1);
            }
            if focused {
                host.set_focus(1);
            }
            if let Some(url) = inner_url {
                load_frame(&self.inner, &url);
            }
            pump(&self.inner);
        }

        fn on_before_close(&self, _browser: Option<&mut Browser>) {
            BROWSER.with_borrow_mut(|b| *b = None);
            let remake = {
                let mut ui = lock(&self.inner.ui);
                std::mem::replace(&mut ui.remaking, false) && !ui.closing
            };
            // Shared frames or not, the copies were for the browser that went.
            lock(&self.inner.frames).take();
            if remake {
                create_browser(&self.inner);
            } else {
                *lock(&self.inner.closed.0) = true;
                self.inner.closed.1.notify_all();
            }
        }

        fn on_before_popup(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            _popup_id: c_int,
            target_url: Option<&CefString>,
            _target_frame_name: Option<&CefString>,
            _target_disposition: WindowOpenDisposition,
            _user_gesture: c_int,
            _popup_features: Option<&PopupFeatures>,
            _window_info: Option<&mut WindowInfo>,
            _client: Option<&mut Option<Client>>,
            _settings: Option<&mut BrowserSettings>,
            _extra_info: Option<&mut Option<DictionaryValue>>,
            _no_javascript_access: Option<&mut c_int>,
        ) -> c_int {
            // A new window is shown in the frame, as a plain click is, or in the system browser.
            if let Some(url) = target_url.map(|u| u.to_string()) {
                link(&self.inner, &url, true);
            }
            1
        }
    }
}

/// A link the writer followed to `url`: the site's own is followed in the frame (`in_frame`:
/// loaded there here, else the frame is already going there) and opened in the writing; another
/// goes to the system browser. Answers whether the navigation it came from is cancelled.
fn link(inner: &Arc<Inner>, url: &str, in_frame: bool) -> bool {
    let origin = lock(&inner.ui).origin.clone();
    match crate::page::link_target(origin.as_deref(), url) {
        LinkTarget::Internal(path) => {
            if in_frame {
                lock(&inner.ui).inner = Some(url.to_string());
                load_frame(inner, url);
            }
            crate::trace::say(|| format!("page   link {path}"));
            inner.app.update(move |s, tx| {
                state::page_link(s, &path, tx);
            });
            in_frame
        }
        LinkTarget::External(to) => {
            crate::sites::open_in_browser(&to);
            true
        }
        LinkTarget::Ignore => true,
    }
}

wrap_display_handler! {
    struct DisplayBuilder {
        inner: Arc<Inner>,
    }

    impl DisplayHandler {
        fn on_console_message(&self, _browser: Option<&mut Browser>, _level: LogSeverity, message: Option<&CefString>, _source: Option<&CefString>, _line: c_int) -> c_int {
            let Some(message) = message.map(|m| m.to_string()) else { return 0 };
            // rubric-live.js says why the page could not follow the writing as a warning.
            if let Some(why) = message.strip_prefix("rubric-live: ") {
                eprintln!("page: live: {why}");
                return 1;
            }
            let Some(said) = message.strip_prefix("rubric:") else { return 0 };
            if let Some(url) = said.strip_prefix("loaded: ") {
                let url = url.to_string();
                lock(&self.inner.ui).inner = Some(url.clone());
                *lock(&self.inner.loaded) = Some(url.clone());
                if url != "about:blank" {
                    eprintln!("page loaded {url} {} ms", self.inner.began.elapsed().as_millis());
                    crate::trace::say(|| format!("page   loaded {url}"));
                    self.inner.app.update_if(move |s, _| {
                        state::page_loaded(s, &url);
                        false
                    });
                }
            }
            1
        }

        fn on_cursor_change(&self, _browser: Option<&mut Browser>, _cursor: c_ulong, type_: CursorType, _custom_cursor_info: Option<&CursorInfo>) -> c_int {
            let raw: cef::sys::cef_cursor_type_t = *type_.as_ref();
            let cursor = keys::cursor(raw as i32);
            self.inner.app.update_if(move |s, _| std::mem::replace(&mut s.page_cursor, cursor) != cursor);
            1
        }
    }
}

wrap_request_handler! {
    struct RequestsBuilder {
        inner: Arc<Inner>,
    }

    impl RequestHandler {
        fn on_before_browse(&self, _browser: Option<&mut Browser>, frame: Option<&mut Frame>, request: Option<&mut Request>, user_gesture: c_int, is_redirect: c_int) -> c_int {
            // Links the writer clicks, and nothing else: the frame page's own loads and scripts
            // moving the page carry no gesture.
            if user_gesture == 0 || is_redirect != 0 {
                return 0;
            }
            let Some(url) = request.map(|r| CefString::from(&r.url()).to_string()) else { return 0 };
            let main = frame.is_some_and(|f| f.is_main() != 0);
            link(&self.inner, &url, main) as c_int
        }

        fn resource_request_handler(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            request: Option<&mut Request>,
            _is_navigation: c_int,
            _is_download: c_int,
            _request_initiator: Option<&CefString>,
            _disable_default_handling: Option<&mut c_int>,
        ) -> Option<ResourceRequestHandler> {
            let url = CefString::from(&request?.url()).to_string();
            let (origin, body) = lock(&self.inner.body).clone()?;
            let rest = url.strip_prefix(origin.trim_end_matches('/'))?;
            let path = rest.split(['?', '#']).next()?;
            (path == FRAME_PATH).then(|| FrameRequestBuilder::new(body))
        }

        fn on_render_process_terminated(&self, _browser: Option<&mut Browser>, status: TerminationStatus, _error_code: c_int, _error_string: Option<&CefString>) {
            let raw: cef::sys::cef_termination_status_t = *status.as_ref();
            let reason = format!("{raw:?}");
            self.inner.app.update(move |s, _| {
                state::page_died(s, &reason);
            });
        }
    }
}

wrap_resource_request_handler! {
    struct FrameRequestBuilder {
        body: Arc<Vec<u8>>,
    }

    impl ResourceRequestHandler {
        // The crate's default answers `RV_CANCEL`.
        fn on_before_resource_load(&self, _browser: Option<&mut Browser>, _frame: Option<&mut Frame>, _request: Option<&mut Request>, _callback: Option<&mut Callback>) -> ReturnValue {
            ReturnValue::CONTINUE
        }

        fn resource_handler(&self, _browser: Option<&mut Browser>, _frame: Option<&mut Frame>, _request: Option<&mut Request>) -> Option<ResourceHandler> {
            Some(FrameBodyBuilder::new(self.body.clone(), Arc::new(AtomicUsize::new(0))))
        }
    }
}

wrap_resource_handler! {
    struct FrameBodyBuilder {
        body: Arc<Vec<u8>>,
        at: Arc<AtomicUsize>,
    }

    impl ResourceHandler {
        fn open(&self, _request: Option<&mut Request>, handle_request: Option<&mut c_int>, _callback: Option<&mut Callback>) -> c_int {
            if let Some(h) = handle_request {
                *h = 1;
            }
            1
        }

        fn response_headers(&self, response: Option<&mut Response>, response_length: Option<&mut i64>, _redirect_url: Option<&mut CefString>) {
            if let Some(r) = response {
                r.set_status(200);
                r.set_mime_type(Some(&"text/html".into()));
                r.set_charset(Some(&"utf-8".into()));
                r.set_header_by_name(Some(&"Cache-Control".into()), Some(&"no-store".into()), 1);
            }
            if let Some(len) = response_length {
                *len = self.body.len() as i64;
            }
        }

        fn read(&self, data_out: *mut u8, bytes_to_read: c_int, bytes_read: Option<&mut c_int>, _callback: Option<&mut ResourceReadCallback>) -> c_int {
            let at = self.at.load(Ordering::Acquire);
            let n = self.body.len().saturating_sub(at).min(bytes_to_read.max(0) as usize);
            if let Some(read) = bytes_read {
                *read = n as c_int;
            }
            if n == 0 || data_out.is_null() {
                return 0;
            }
            // SAFETY: CEF gives `bytes_to_read` writable bytes at `data_out`, and `n` is no more.
            unsafe { std::ptr::copy_nonoverlapping(self.body[at..].as_ptr(), data_out, n) };
            self.at.store(at + n, Ordering::Release);
            1
        }

        fn cancel(&self) {}
    }
}

wrap_context_menu_handler! {
    struct MenuBuilder {
        inner: Arc<Inner>,
    }

    impl ContextMenuHandler {
        fn on_before_context_menu(&self, _browser: Option<&mut Browser>, _frame: Option<&mut Frame>, _params: Option<&mut ContextMenuParams>, model: Option<&mut MenuModel>) {
            // No menu: the page's right-click menu is the app's, later.
            if let Some(model) = model {
                model.clear();
            }
        }
    }
}

wrap_client! {
    struct ClientBuilder {
        render: RenderHandler,
        load: LoadHandler,
        life: LifeSpanHandler,
        display: DisplayHandler,
        requests: RequestHandler,
        menu: ContextMenuHandler,
    }

    impl Client {
        fn render_handler(&self) -> Option<cef::RenderHandler> {
            Some(self.render.clone())
        }

        fn load_handler(&self) -> Option<cef::LoadHandler> {
            Some(self.load.clone())
        }

        fn life_span_handler(&self) -> Option<cef::LifeSpanHandler> {
            Some(self.life.clone())
        }

        fn display_handler(&self) -> Option<cef::DisplayHandler> {
            Some(self.display.clone())
        }

        fn request_handler(&self) -> Option<cef::RequestHandler> {
            Some(self.requests.clone())
        }

        fn context_menu_handler(&self) -> Option<cef::ContextMenuHandler> {
            Some(self.menu.clone())
        }
    }
}

wrap_app! {
    struct AppBuilder {
        switches: Arc<Vec<super::choice::Switch>>,
    }

    impl App {
        fn on_before_command_line_processing(&self, process_type: Option<&CefStringUtf16>, command_line: Option<&mut CommandLine>) {
            let Some(command_line) = command_line else { return };
            if process_type.is_some_and(|t| !t.to_string().is_empty()) {
                return;
            }
            command_line.append_switch_with_value(Some(&"ozone-platform".into()), Some(&"x11".into()));
            command_line.append_switch(Some(&"noerrdialogs".into()));
            for (name, value) in self.switches.iter() {
                match value {
                    Some(v) => command_line.append_switch_with_value(Some(&name.as_str().into()), Some(&v.as_str().into())),
                    None => command_line.append_switch(Some(&name.as_str().into())),
                }
            }
        }
    }
}

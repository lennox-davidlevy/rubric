//! The page on offscreen Chromium, against the CEF SDK: `cargo test --features chromium --test
//! chromium -- --ignored`, with `CEF_PATH` set and `rubric-page-helper` built, on an X display
//! (Xvfb with lavapipe is enough: nothing is shown, and with no shared frames the page falls back
//! to CPU frames). CEF starts once per process, on its main thread, so this test has no harness.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use rubric_app::page::PageCmd;
use rubric_app::state::State;

/// Serves one small page at any path, as long as the process runs.
fn serve() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = listener.local_addr().expect("port").port();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut stream = stream;
            let mut buf = [0u8; 4096];
            let _ = stream.read(&mut buf);
            let body = "<!doctype html><title>t</title><body style=\"background:#c33\"><p>page</p></body>";
            let _ = write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
        }
    });
    port
}

fn wait_for(what: &str, limit: Duration, mut ok: impl FnMut() -> bool) {
    let start = Instant::now();
    while !ok() {
        assert!(start.elapsed() < limit, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn main() {
    if !std::env::args().any(|a| a == "--ignored" || a == "--include-ignored") {
        println!("chromium: ignored (needs the CEF SDK and an X display; run with --ignored)");
        return;
    }
    // A runtime folder of its own, so the profile this run makes and removes is easy to check.
    let runtime = std::env::temp_dir().join(format!("rubric-cef-test-{}", std::process::id()));
    std::fs::create_dir_all(&runtime).expect("runtime folder");
    // SAFETY: no other thread is running yet.
    unsafe { std::env::set_var("XDG_RUNTIME_DIR", &runtime) };
    let profile = rubric_app::chromium::profile::folder(&runtime, std::process::id());

    let port = serve();
    let app = rune::App::new(rune::AppSpec::new(
        "chromium-test",
        (800.0, 600.0),
        || State::open(PathBuf::from("/nonexistent/post.md"), String::new()),
        rubric_app::view,
    ));
    let page = rubric_app::chromium::attach(app.handle(), 1.0, Instant::now()).expect("CEF starts");
    assert!(profile.is_dir(), "the run's profile folder exists while CEF runs");
    page.send(PageCmd::Bounds { x: 0, y: 0, w: 640, h: 480 });
    let url = format!("http://127.0.0.1:{port}/posts/first/");
    page.send(PageCmd::Load(url.clone()));

    // The frame page says what it loaded, from inside the site's origin.
    wait_for("the frame to load the page", Duration::from_secs(20), || page.loaded().as_deref() == Some(url.as_str()));
    // With no render node to copy on (lavapipe), no shared frame is shown: within the deadline it
    // falls back, and CPU frames come.
    let gpu = rune::native_surface::linux::import_target().and_then(|t| t.render_node).is_some();
    let (surface, _) = page.surfaces();
    wait_for("frames", Duration::from_secs(20), || (gpu || page.cpu_frames()) && surface.latest().is_some());
    let first = surface.revision();
    page.send(PageCmd::Zoom(1.5));
    wait_for("a new frame after a zoom", Duration::from_secs(10), || surface.revision() != first);

    page.close();
    rubric_app::chromium::shutdown();
    assert!(!profile.exists(), "the profile folder is removed at shutdown");
    let _ = std::fs::remove_dir_all(&runtime);
    println!("chromium: ok");
}

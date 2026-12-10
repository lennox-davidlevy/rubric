//! The page: the site's page in offscreen Chromium (`crate::chromium`), drawn by Rune in the page
//! pane. What needs no browser lives here: the commands, the frame page, where links go, and the
//! page process's life.

#[derive(Clone, Debug, PartialEq)]
pub enum PageCmd {
    /// The pane's size under the Draft strip, in device pixels.
    Size { w: u32, h: u32 },
    Load(String),
    /// Audio and video off, for the rest of the run.
    MediaOff,
    /// The address the page had, loaded again.
    Reload,
    /// The page's zoom factor (1.0 = 100%). Used only at 100% and over; under it the frame scales.
    Zoom(f64),
    /// The site's page in the frame: `width` points wide (0 fills the pane, unscaled), drawn at
    /// `scale`. `anchor`, a point in the pane, stays over the same place in the page.
    Frame { width: f32, scale: f32, anchor: Option<(f32, f32)> },
    /// The ground around the sheet and its hairline, as CSS colors.
    Colors { ground: String, line: String },
    Close,
}

/// The page the browser holds: one frame with the site's page at `url` inside it. With a
/// `width`, the frame is that many points wide and scaled by `scale`, centered on the `ground`
/// with a `line` either side, so a page pulled back keeps its own layout: its viewport stays the
/// real width and nothing rewraps. With none (0), the frame fills the pane, unscaled. The page is
/// laid out in the top left `size.0` points of its view's `size.1` (`size_call`), and the frame's
/// media is kept from playing by itself when `media_off`. Served on the site's origin, so its
/// script reaches the frame's scroll. It waits for the server to answer before loading the page,
/// and says each page the frame loads (`loaded: <url>`).
pub fn frame_html(url: &str, width: f32, scale: f32, ground: &str, line: &str, media_off: bool, size: ([i32; 2], [i32; 2])) -> String {
    // A JSON string, with `<` escaped so nothing in it can close the script.
    let js = |v: &str| serde_json::to_string(v).unwrap_or_else(|_| "\"\"".into()).replace('<', "\\u003c");
    let ([w, h], [vw, vh]) = size;
    FRAME_HTML
        .replace("__ALLOW__", if media_off { r#" allow="autoplay 'none'""# } else { "" })
        .replace("__URL__", &js(url))
        .replace("__WIDTH__", &format!("{width}"))
        .replace("__SCALE__", &format!("{scale}"))
        .replace("__GROUND__", &js(ground))
        .replace("__LINE__", &js(line))
        .replace("__SIZE__", &format!("[{w},{h},{vw},{vh}]"))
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
  // The pane, in the page's own pixels: `size` is [pane w, h, view w, h] in points, and the
  // view's own pixels carry the page's zoom.
  const vw = () => Math.round(size[0] * innerWidth / size[2]);
  const vh = () => Math.round(size[1] * innerHeight / size[3]);
  // The sheet's left edge in the pane, and the room either side of it.
  const left = () => Math.max(0, (vw() - w.offsetWidth) / 2) - v.scrollLeft;
  const lay = () => {
    v.style.width = vw() + "px";
    v.style.height = vh() + "px";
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
  // A zoom changes the view's own pixels.
  addEventListener("resize", () => { lay(); keep(); });
  window.rubricSize = (w, h, vw, vh) => { size = [w, h, vw, vh]; lay(); keep(); };
  // The wheel over the ground scrolls the page, as it does over the sheet.
  addEventListener("wheel", (e) => {
    if (e.ctrlKey || !width || Math.abs(e.deltaY) <= Math.abs(e.deltaX)) return;
    try { f.contentWindow.scrollBy(0, e.deltaY / scale); } catch {}
  }, { passive: true });
  rubricColors(__GROUND__, line);
  // To the app, through the console with a `rubric:` prefix.
  const say = (m) => console.debug("rubric:" + m);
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

/// The page: offscreen Chromium, in a build with the `chromium` feature on Linux.
#[cfg(all(feature = "chromium", target_os = "linux"))]
pub use crate::chromium::Page;

/// No page: a build without the `chromium` feature, or off Linux. It is never made.
#[cfg(not(all(feature = "chromium", target_os = "linux")))]
pub enum Page {}

#[cfg(not(all(feature = "chromium", target_os = "linux")))]
impl Page {
    pub fn send(&self, _cmd: PageCmd) {
        match *self {}
    }
    pub fn close(self) {
        match self {}
    }
    pub fn surfaces(&self) -> (&rune::NativeSurface, &rune::NativeSurface) {
        match *self {}
    }
    pub fn input(&self, _input: crate::chromium::Input) {
        match *self {}
    }
    pub fn set_view(&self, _shown: bool, _scale: f32) {
        match *self {}
    }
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
        let html = frame_html("http://127.0.0.1:1415/a\"b</script>/", 1200.0, 0.5, "#e8e6e1ff", "#d9d6cfff", false, ([800, 600], [2560, 1440]));
        assert!(html.contains(r#"const src = "http://127.0.0.1:1415/a\"b\u003c/script>/";"#), "{html}");
        assert_eq!(html.matches("</script>").count(), 1, "only the script's own end");
        assert!(html.contains("let width = 1200, scale = 0.5"));
        // Laid out at the pane's size inside the larger view from its first paint.
        assert!(html.contains("size = [800,600,2560,1440]"), "{html}");
    }

    #[test]
    fn unit_scale_framed_sheet_skips_css_transform() {
        let html = frame_html("http://127.0.0.1:1415/", 1200.0, 1.0, "#e8e6e1ff", "#d9d6cfff", false, ([800, 600], [2560, 1440]));
        assert!(html.contains("if (Math.abs(scale - 1) < 1e-4)"));
        assert!(html.contains(r#"f.style.transform = "none";"#));
        assert!(html.contains("f.style.transform = `scale(${scale})`;"));
    }
}

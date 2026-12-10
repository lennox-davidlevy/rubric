//! What Chromium is started with and how the page is painted: the ANGLE backend for the GPU
//! Rune draws on, and the fall back from shared GPU frames to CPU frames (`OnPaint`).

/// A Chromium switch: its name, and its value if it has one.
pub type Switch = (String, Option<String>);

/// The switches for the GPU whose kernel driver is `driver`: NVIDIA's draws no shared frames
/// through Chromium's default GL path, so it goes through ANGLE on Vulkan; Mesa's drivers
/// (`i915`, `xe`, `amdgpu`, `radeon`) and an unknown GPU keep Chromium's default.
pub fn switches_for_driver(driver: Option<&str>) -> Vec<Switch> {
    match driver {
        Some("nvidia") => vec![("use-angle".into(), Some("vulkan".into()))],
        _ => Vec::new(),
    }
}

/// `RUBRIC_PAGE_SWITCHES`: comma-separated `name` or `name=value`, with any leading dashes.
pub fn parse_switches(list: &str) -> Vec<Switch> {
    list.split(',')
        .map(|s| s.trim().trim_start_matches('-'))
        .filter(|s| !s.is_empty())
        .map(|s| match s.split_once('=') {
            Some((k, v)) => (k.to_string(), Some(v.to_string())),
            None => (s.to_string(), None),
        })
        .collect()
}

/// The switches Chromium starts with: `overridden` (`RUBRIC_PAGE_SWITCHES`) when set, else
/// those for `driver`.
pub fn switches(driver: Option<&str>, overridden: Option<&str>) -> Vec<Switch> {
    match overridden {
        Some(list) => parse_switches(list),
        None => switches_for_driver(driver),
    }
}

/// What Chromium always starts with, whatever the GPU: X11 through XWayland, no error dialogs,
/// and none of a browser's own extras. The system's extensions (`/usr/share/chromium/extensions`)
/// would install from the Chrome Web Store into the page and open windows of their own; the
/// component updater and background networking fetch Google's lists and models; the system's
/// keyring may ask to be unlocked; and a page could pop desktop notifications.
pub const ALWAYS: &[(&str, Option<&str>)] = &[
    ("ozone-platform", Some("x11")),
    ("noerrdialogs", None),
    ("disable-extensions", None),
    ("disable-component-update", None),
    ("disable-background-networking", None),
    ("password-store", Some("basic")),
    ("disable-notifications", None),
];

/// `ALWAYS`, then `gpu` (`switches`).
pub fn with_always(gpu: Vec<Switch>) -> Vec<Switch> {
    ALWAYS.iter().map(|(k, v)| (k.to_string(), v.map(str::to_string))).chain(gpu).collect()
}

/// The kernel driver behind a render node (`/dev/dri/renderD128` → `nvidia`), from
/// `<sys>/class/drm/<node>/device/driver`.
pub fn driver_of(sys: &std::path::Path, render_node: &str) -> Option<String> {
    let node = std::path::Path::new(render_node).file_name()?;
    let link = std::fs::read_link(sys.join("class/drm").join(node).join("device/driver")).ok()?;
    Some(link.file_name()?.to_string_lossy().into_owned())
}

/// How long after the first load the page waits for a shared GPU frame before painting on the CPU.
pub const NO_FRAMES_MS: u64 = 3_000;

/// How frames reach the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Paint {
    /// Shared GPU frames (`OnAcceleratedPaint`), copied into the app's own dmabufs.
    Shared,
    /// CPU frames (`OnPaint`), uploaded by Rune.
    Bytes,
}

/// Why the page left shared frames for CPU frames.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Why {
    /// No shared frame came within `NO_FRAMES_MS` of the first load.
    NoFrames,
    /// Chromium's `(fourcc, modifier)` is not one Rune imports.
    Format { fourcc: u32, modifier: u64 },
    /// Chromium's frame could not be imported or copied on the app's own device.
    Import(String),
    /// Rune could not take or show a frame.
    Push(String),
}

/// The fall back from shared frames to CPU frames: it happens once, for the first reason seen,
/// and never goes back. Plain data, so the tests need no CEF.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fallback {
    paint: Paint,
    loaded_ms: Option<u64>,
    framed: bool,
}

impl Fallback {
    pub fn new(paint: Paint) -> Self {
        Self { paint, loaded_ms: None, framed: false }
    }

    pub fn paint(&self) -> Paint {
        self.paint
    }

    /// A page finished loading at `now_ms`; the first one starts the wait for a frame.
    pub fn loaded(&mut self, now_ms: u64) {
        self.loaded_ms.get_or_insert(now_ms);
    }

    /// A shared frame arrived in `fourcc` and `modifier`; `importable` is what Rune imports
    /// (`import_formats`). Answers the reason to fall back when Rune cannot take it.
    pub fn frame(&mut self, fourcc: u32, modifier: u64, importable: &[(u32, u64)]) -> Option<Why> {
        if self.paint != Paint::Shared {
            return None;
        }
        if !importable.contains(&(fourcc, modifier)) {
            return self.fail(Why::Format { fourcc, modifier });
        }
        self.framed = true;
        None
    }

    /// Checked at `now_ms`: the reason to fall back when no shared frame came in time.
    pub fn check(&mut self, now_ms: u64) -> Option<Why> {
        let waited = self.loaded_ms.is_some_and(|t| now_ms.saturating_sub(t) >= NO_FRAMES_MS);
        if self.paint == Paint::Shared && !self.framed && waited {
            return self.fail(Why::NoFrames);
        }
        None
    }

    /// Shared frames failed for `why`: answers it the first time, and paints on the CPU from then.
    pub fn fail(&mut self, why: Why) -> Option<Why> {
        if self.paint != Paint::Shared {
            return None;
        }
        self.paint = Paint::Bytes;
        Some(why)
    }
}

/// Chromium's frame rate at rest: animations, video and live reload keep their own pace.
pub const REST_FPS: i32 = 60;
/// How long after the last scroll, drag, key or resize the page goes back to `REST_FPS`.
pub const MOVING_MS: u64 = 450;

/// While the page moves, Chromium paints at twice the screen's rate: Chromium's timer and the
/// screen's are not in step, and at one frame per refresh some refreshes find no new frame.
pub fn moving_fps(refresh_hz: f32) -> i32 {
    ((refresh_hz * 2.0).round() as i32).clamp(120, 240)
}

/// Chromium's view and the pane it shows, in points. The view is kept at least as large as the
/// largest screen and every pane so far, so a pane resize lays the page out again inside it
/// instead of resizing it: a resized view shows Chromium's old picture for a frame first.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sizes {
    pub view: [i32; 2],
    pub pane: [i32; 2],
}

/// The view and pane for a pane of `pane_px` device pixels at `scale`, with the view at least
/// `screen_px` and never smaller than `was` (device pixels too, the view's last).
pub fn sizes(was: [i32; 2], pane_px: [i32; 2], screen_px: Option<[i32; 2]>, scale: f32) -> ([i32; 2], Sizes) {
    let screen = screen_px.unwrap_or([1, 1]);
    let view_px = [0, 1].map(|i| was[i].max(pane_px[i]).max(screen[i]).max(1));
    let points = |px: i32, round: fn(f32) -> f32| (round(px as f32 / scale) as i32).max(1);
    let sizes = Sizes {
        view: view_px.map(|px| points(px, f32::ceil)),
        pane: pane_px.map(|px| points(px, f32::round)),
    };
    (view_px, sizes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nvidia_gets_angle_on_vulkan_and_mesa_or_unknown_the_default() {
        assert_eq!(switches_for_driver(Some("nvidia")), vec![("use-angle".to_string(), Some("vulkan".to_string()))]);
        for mesa in ["i915", "xe", "amdgpu", "radeon"] {
            assert!(switches_for_driver(Some(mesa)).is_empty(), "{mesa}");
        }
        assert!(switches_for_driver(None).is_empty());
    }

    #[test]
    fn the_environment_overrides_the_drivers_switches() {
        assert_eq!(
            switches(Some("nvidia"), Some("--use-angle=gl, disable-gpu ,")),
            vec![("use-angle".to_string(), Some("gl".to_string())), ("disable-gpu".to_string(), None)],
        );
        assert!(switches(Some("nvidia"), Some("")).is_empty(), "set but empty: no switches");
    }

    #[test]
    fn no_extension_update_keyring_or_notification_whatever_the_gpu_switches() {
        let has = |list: &[Switch], name: &str| list.iter().any(|(k, _)| k == name);
        for gpu in [switches(Some("nvidia"), None), switches(Some("nvidia"), Some("")), switches(None, Some("use-angle=gl"))] {
            let all = with_always(gpu.clone());
            for name in ["disable-extensions", "disable-component-update", "disable-background-networking", "disable-notifications"] {
                assert!(has(&all, name), "{name} in {all:?}");
            }
            assert!(all.contains(&("password-store".into(), Some("basic".into()))));
            assert!(gpu.iter().all(|s| all.contains(s)), "the GPU's switches are kept");
        }
    }

    #[test]
    fn the_driver_is_read_from_the_render_nodes_device_link() {
        let sys = std::env::temp_dir().join(format!("rubric-sys-{}", std::process::id()));
        let dev = sys.join("class/drm/renderD128/device");
        std::fs::create_dir_all(&dev).unwrap();
        std::fs::create_dir_all(sys.join("bus/pci/drivers/amdgpu")).unwrap();
        std::os::unix::fs::symlink(sys.join("bus/pci/drivers/amdgpu"), dev.join("driver")).unwrap();
        assert_eq!(driver_of(&sys, "/dev/dri/renderD128").as_deref(), Some("amdgpu"));
        assert_eq!(driver_of(&sys, "/dev/dri/renderD129"), None);
        std::fs::remove_dir_all(&sys).unwrap();
    }

    const ARGB: u32 = 0x34325241;

    #[test]
    fn no_shared_frame_in_time_after_the_first_load_falls_back_once() {
        let mut f = Fallback::new(Paint::Shared);
        assert_eq!(f.check(10_000), None, "nothing loaded: no clock");
        f.loaded(1_000);
        f.loaded(2_500);
        assert_eq!(f.check(1_000 + NO_FRAMES_MS - 1), None);
        assert_eq!(f.check(1_000 + NO_FRAMES_MS), Some(Why::NoFrames), "timed from the first load");
        assert_eq!(f.paint(), Paint::Bytes);
        assert_eq!(f.check(99_000), None, "said once");
    }

    #[test]
    fn a_shared_frame_in_time_keeps_shared_frames() {
        let mut f = Fallback::new(Paint::Shared);
        f.loaded(0);
        assert_eq!(f.frame(ARGB, 7, &[(ARGB, 7)]), None);
        assert_eq!(f.check(60_000), None);
        assert_eq!(f.paint(), Paint::Shared);
    }

    #[test]
    fn a_format_rune_cannot_import_falls_back() {
        let mut f = Fallback::new(Paint::Shared);
        assert_eq!(f.frame(ARGB, 0x0300000000606014, &[(ARGB, 0)]), Some(Why::Format { fourcc: ARGB, modifier: 0x0300000000606014 }));
        assert_eq!(f.paint(), Paint::Bytes);
        assert_eq!(f.frame(ARGB, 0, &[(ARGB, 0)]), None, "CPU frames from then");
    }

    #[test]
    fn an_import_or_push_error_falls_back_and_only_the_first_is_answered() {
        let mut f = Fallback::new(Paint::Shared);
        assert_eq!(f.fail(Why::Import("no device".into())), Some(Why::Import("no device".into())));
        assert_eq!(f.fail(Why::Push("lost".into())), None);
        assert_eq!(f.paint(), Paint::Bytes);
        let mut cpu = Fallback::new(Paint::Bytes);
        assert_eq!(cpu.fail(Why::Push("lost".into())), None, "already on the CPU");
    }

    #[test]
    fn moving_paints_twice_the_screens_rate_within_bounds() {
        assert_eq!(moving_fps(60.0), 120);
        assert_eq!(moving_fps(100.0), 200);
        assert_eq!(moving_fps(144.0), 240, "capped");
        assert_eq!(moving_fps(30.0), 120, "never below 120");
    }

    #[test]
    fn a_pane_resize_inside_the_screen_keeps_the_view_and_a_larger_pane_grows_it() {
        let screen = Some([2560, 1440]);
        let (px, a) = sizes([1, 1], [1266, 1345], screen, 1.0);
        assert_eq!(a, Sizes { view: [2560, 1440], pane: [1266, 1345] });
        let (px, b) = sizes(px, [800, 1345], screen, 1.0);
        assert_eq!(b.view, a.view, "a smaller pane does not shrink the view");
        assert_eq!(b.pane, [800, 1345]);
        let (px, c) = sizes(px, [3000, 1345], screen, 1.0);
        assert_eq!(c.view, [3000, 1440], "a pane past the screen grows it");
        let (_, d) = sizes(px, [800, 600], None, 1.0);
        assert_eq!(d.view, [3000, 1440], "and it stays grown");
    }

    #[test]
    fn the_view_in_points_covers_the_pane_at_any_scale() {
        for scale in [1.0, 1.0833, 1.25, 1.5, 2.0] {
            for w in [565, 1266, 1267, 1999] {
                let (_, s) = sizes([1, 1], [w, 900], None, scale);
                assert!(s.view[0] >= s.pane[0] && (s.view[0] as f32 * scale) >= w as f32, "{scale} {w}: {s:?}");
            }
        }
        let (_, s) = sizes([1, 1], [1266, 1345], None, 1.0833);
        assert_eq!(s.pane, [1169, 1242], "the pane rounds as before");
    }
}

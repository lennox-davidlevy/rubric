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
}

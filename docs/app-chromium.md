# Chromium for the page

Plan for replacing the WebKitGTK page (wry 0.57, an X11 child window) with offscreen Chromium (CEF) drawn by Rune. Two builder sittings, done before step 8 (Package for Linux), so the package is built once, around Chromium. Worked per [workflow.md](workflow.md).

## Decided (David, 2026-12-10)

1. Do it now, before step 8.
2. The ~100 MB compressed runtime and owning Chromium updates are accepted.
3. Chromium's helper processes run as a separate small helper binary, not `rubric-app` re-run. Helpers then load no Rune, wgpu or spellbook, `rubric-app`'s command line stays clean, and it matches CEF's helper model on macOS.
4. WebKit is removed in sitting 2. CEF's `OnPaint` CPU path is the fallback.
5. The spike (`spikes/cef-offscreen/`) does not go to `main`. It stays on `testing-chromium` and is dropped once sitting 1 lands.
6. The work happens on branch `chromium` from `main`, without the spike.
7. The frame page is served at `/.rubric/frame` on the site's origin.

## Why

On the test site (`~/Sites/test-stie`), RTX 5090, 2560×1440 at scale 1:

| Page | WebKit today | Offscreen Chromium (spike) |
|---|---|---|
| Post with the animated code block | ~75% CPU | ~16–20% |
| Posts page | ~20% | ~7% |

The spike, its results and how to run it are in `spikes/cef-offscreen/README.md` on `testing-chromium`. Chromium renders offscreen on ANGLE over Vulkan, and each frame stays on the graphics card as a dmabuf that Rune draws (`NativeSurface::push_dmabuf`, Rune `1f01326`). CSS is not limited in any way.

## Where the work happens

- **Branch:** `chromium` from `main`, carrying this plan and not the spike. One commit per sitting, one merge when sitting 2 is done.
- **CEF:** the `cef` crate, pinned `=158.1.0` (CEF 158.0.7, Chromium 158.0.8127.108). The SDK is in `~/.cache/rubric/cef-158.0.7/`; builds find it through `CEF_PATH`.
- **Cargo feature `chromium` in `app/`**, off by default. Plain `cargo test`, the headless suite and `--snap` never need the CEF SDK. Without the feature, the page module compiles to the stub non-Linux builds already use (`page.rs:815-832`).
- **Helper:** a new package `app/page-helper/` that depends only on `cef`. Its `main` is `execute_process` and nothing else. `rubric-app` points CEF at it with `browser_subprocess_path`, found beside its own executable.
- **Displays:** the builder never opens a window on David's display. The `OnPaint` path is tested on a private Xvfb with lavapipe, where no GPU frames come. The GPU path is checked by David, or by the builder only with his OK in that sitting.

## The page's duties, today and on Chromium

From the inventory of `app/src/page.rs`, `app/src/state.rs` and `app/src/main.rs`:

| Duty | Today | Chromium |
|---|---|---|
| Size and place (`Bounds`, `page_laid_out`) | X11 child bounds | The `page` element (`lib.rs:184-188`) carries `native_surface`. Layout sets `view_rect` and calls `was_resized`. |
| Hide (`park_page_now`, off-window point) | Move the window away | `was_hidden(true)` and nothing drawn |
| Slides (`Move`, `begin_view_slide`, `begin_cover_slide`) | Move the toplevel | An offset on the `page` element, drawn by Rune |
| Load (`Load`, `FRAME_HTML` at the site origin, `load_html`) | `load_html` with a base URL | Serve the frame page at `/.rubric/frame` on the site's origin from a `ResourceRequestHandler`, so its `HEAD` polling and iframe stay same-origin |
| `Frame`, `Colors` | `evaluate_script` | `frame.execute_java_script`, same scripts (`frame_call`, `colors_call`) |
| `Zoom`, Ctrl+wheel (`page_wheel_zoom`) | `view.zoom`, GTK wheel hook | `host.set_zoom_level(ln(z)/ln(1.2))`. Ctrl+wheel is caught in the element's `on_wheel` before forwarding. |
| `Reload` (to the last inner address) | Reload frame | Same, through `load_url` |
| `MediaOff`, `Life` (restart once, stop on a second death within 10 s) | WebKit settings, `web_process_terminated` | `RequestHandler::on_render_process_terminated` calls `died`. Media off means recreating the browser with autoplay and audio blocked. `Life` is unchanged. |
| Links (`link_target`: internal follows, external opens the browser, new windows load in the frame) | `connect_decide_policy` | `on_before_browse` (user gesture only), `LifeSpanHandler::on_before_popup` returning true, then the same `link` and `open_in_browser` calls |
| `loaded: <url>` and `live: <why>` from the frame page | WebKit message handler | `DisplayHandler::on_console_message` with a `rubric:` prefix (no renderer-side code). `FRAME_HTML` and `rubric-live.js` post through `console.debug` in Chromium mode. |
| Presses while covered (`page_pressed_covered`) | GTK press hook | Ordinary Rune hit testing: covers are Rune elements above the page |
| Keys (`hook_keys`, `Keys`, `keys_held`, `gdk_key_to_rune`) | GDK hooks on two windows | Rune focus. The page element is focusable; while focused it forwards keys, except `toolbar::window_chord` keys, which stay with the app. A press on the page focuses it; `app_pressed` takes focus back. |
| Scale (`gdk_window_scale`) | GDK window scale | `screen_info.device_scale_factor` = Rune's window scale |

Kept unchanged: the state layer's `PageCmd` sequences and the headless tests that assert them (`app/tests/headless.rs`), apart from what sitting 2 removes.

## Sitting 1: the page on Chromium, behind a switch

Start the app with `RUBRIC_PAGE=chromium` in a `--features chromium` build. WebKit stays the default.

### 1. Torn frames, first

Chromium reuses a dmabuf as soon as `on_accelerated_paint` returns. Rune keeps sampling the last pushed frame, which on a still page can be for seconds. An acquire fence doesn't fix this: it orders Chromium's write before Rune's read, but not Chromium's next write after it. Blocking CEF's UI thread until Rune reports `on_read` can deadlock, because for a directly sampled frame `on_read` fires only after the next frame replaces it. Rune at `1f01326` has no mode that copies a dmabuf and then releases it (`push_gpu_frame` takes the same direct path as `push_dmabuf`), and no public access to its device.

So the app makes one GPU-to-GPU copy into buffers it owns (`app/src/chromium/frames.rs`):

- **Its own Vulkan device,** through `ash` (already in the tree through wgpu), on the render node Rune imports on (`import_target`).
- **Three exportable images per size,** allocated with a `(fourcc, modifier)` from Rune's `import_formats`, preferring CEF's own. Each is exported once as a dmabuf and wrapped once as a `DmabufBuffer`, so Rune's identity cache hits every frame.
- **Per paint:** import CEF's dmabuf, cached by `(st_dev, st_ino)` of plane 0. Pick a slot Rune isn't holding (in flight until its `on_read`), record the copy, submit, and wait on a `VkFence` before returning to CEF. That wait is sub-millisecond and never depends on Rune's thread. Then push the slot with `on_read` freeing it. If no slot is free, drop the frame and count it; never wait.
- **On resize:** drop both the slot pool and the CEF import cache for the old size.
- **Done when:** a still page, continuous scrolling and the resize drags all hold 60 frames a second with no buffer read while written. Debug counters prove it, and they stay in the code behind `RUBRIC_PAGE_STATS=1`. CPU stays within a few points of the spike's.

### 2. Startup, profile, threads

- **No CEF work before `rune::run`.** Initialize in the window-ready hook (`main.rs:1348`, where WebKit attaches today), on the main thread, with `multi_threaded_message_loop`. Verify that the hook runs on the main thread, which CEF requires.
- **Settings:** `windowless_rendering_enabled`, `browser_subprocess_path` (the helper), `resources_dir_path` and `locales_dir_path` from the CEF location. `root_cache_path` is per instance: `$XDG_RUNTIME_DIR/rubric/cef-<pid>`, removed on exit, with stale folders whose process is gone swept at start, so two Rubric windows never fight over Chromium's profile lock.
- **Commands to CEF's UI thread:** `post_task`, replacing GTK's idle queue. **Events back:** `AppHandle::update`, as today.
- **Shutdown:** `Page::close` closes the browser and `shutdown()` runs after `rune::run` returns.
- **Library path in development:** an rpath to `CEF_PATH`, set by `app/build.rs` when the feature is on. Packaging sets `$ORIGIN` in step 8.

### 3. GPU choice and fallback

- **Switches are process-wide and fixed at initialize,** so the ANGLE backend is chosen once, from the driver behind Rune's render node (`/sys/class/drm/<node>/device/driver`): `nvidia` gets `--use-angle=vulkan`, and Mesa drivers (`i915`, `xe`, `amdgpu`, `radeon`) get Chromium's default. `RUBRIC_PAGE_SWITCHES` overrides it for testing.
- **`shared_texture_enabled` is fixed when the browser is created.** The fallback closes the browser and recreates it with `shared_texture_enabled = 0` (`OnPaint`, then `push_bytes`). It falls back when CEF's `(fourcc, modifier)` is not in Rune's `import_formats`, when an import or push fails, or when no accelerated frame arrives within 3 s of the first load. It logs which happened, once.
- **Test:** the fallback works on private Xvfb with lavapipe, where it must kick in by itself.

### 4. The rest of the page

- **Every row of the duties table above.**
- **Cursor:** `DisplayHandler::on_cursor_change` maps CEF's cursor type to Rune's `Cursor` (pointer, text, grab, resize, not-allowed, default for anything else). It is stored in state and set on the page element with `.cursor(..)`.
- **Popups:** `PaintElementType::POPUP` (an open `<select>`) is drawn by a second `NativeSurface` at the rect from `on_popup_show` / `on_popup_size`, above the page. Its frames go through the same copy path.
- **Context menu:** `ContextMenuHandler::on_before_context_menu` clears the model, so there is no menu. The roadmap's own right-click menu on a part comes later.
- **HiDPI:** `view_rect` and pointer coordinates are in logical points; dmabufs are in physical pixels (`device_scale_factor` × points). The element draws them with `surface_unscaled(true)`. Check at scale 1 and 2.
- **Typing, IME, clipboard:** keys and text as in the spike (named keys as `RAWKEYDOWN`/`KEYUP` with Windows key codes, text as `CHAR`). IME preedit and commit go through `ime_set_composition` / `ime_commit_text`, with `on_ime_composition_range_changed` feeding Rune's IME cursor rect. Check that Ctrl+C, X, V and A work inside the page. If CEF's own clipboard doesn't reach the desktop's, route them to `frame.copy` / `cut` / `select_all`, and paste Rune's clipboard text with `frame.paste` or `ime_commit_text`.

### Tests (fast, no CEF needed unless noted)

- **Translation:** Rune key to CEF key event (named keys, text, chords, modifiers) and CEF cursor to Rune `Cursor`.
- **Backend choice:** driver name to switches.
- **Fallback:** the state machine (no frames, unknown modifier, import error, each leading to `OnPaint`).
- **Slot pool:** frames rotate only through free slots, a held slot is never handed out, and resizing evicts everything. Test the bookkeeping, not Vulkan.
- **Profile path:** per-instance path, and sweeping only dead folders.
- **One `--ignored` test with the feature:** start CEF on private Xvfb, load a local page, receive `rubric:loaded`, and get `OnPaint` frames through the fallback.

### Done when

- Every duty in the table works under `RUBRIC_PAGE=chromium`.
- `cargo test`, the headless suite and `cargo test --features chromium` pass.
- The private-Xvfb test passes.
- David checks the GPU path on his machine: the CPU table above, with the post near 20% and the Posts page near 7%, plus typing, IME, clipboard, a `<select>`, cursors, and scale 2.

## Sitting 2: Chromium is the page, WebKit goes

- **Defaults:** `chromium` becomes a default feature for release builds. `cargo test` without features still builds and runs without the SDK.
- **Remove:** wry, webkit2gtk, gtk and gdkx11 from `Cargo.toml`; the WebKit half of `page.rs` (thread, GDK key hooks, `gdk_key_to_rune` and its test, `gdk_window_scale`); parking and the off-window point; `Keys` and `keys_held`; the covered-press swallowing; `RUBRIC_WAYLAND` and `RUBRIC_NO_PAGE` special cases, if nothing else needs them; and `x11_session`'s X11 and `WEBKIT_*` parts. Update `run-nested.sh` to drop `GDK_BACKEND` and `WEBKIT_*`.
- **Rewrite tests:** headless tests that assert `Move`, `Keys` or parking commands now assert the element offset, focus and hidden state.
- **Run the app window native on Wayland.** Chromium itself keeps `--ozone-platform=x11` through XWayland; its Wayland mode with offscreen shared textures is a separate, later check. Retest whether `XMODIFIERS=@im=none` is still needed for Rune's IME on Wayland, and drop it if not.
- **Measure on the real app:** the CPU table, and the typing measure (`cargo run --release --features bench --bin typing -- --server`) against the WebKit numbers from before the branch.
- **Then:** delete the spike from `testing-chromium`, and point step 8's plan at CEF (sandbox: `chrome-sandbox` setuid or user namespaces, stripping `libcef.so` to ~272 MB, `$ORIGIN` rpath, the helper beside the app).

### Done when

- No WebKit, GTK or X11 code is left in `app/`.
- The app runs on Wayland with Chromium as the page.
- Every suite passes.
- The measurements are recorded here.

## Not in these sittings

- Chromium on Wayland ozone.
- Intel and AMD hardware: the backend choice and fallback are built for them but untested until such a machine is available.
- The Mac page. Chromium hands over an IOSurface there and Rune takes one (`PixelBuffer::from_io_surface`), so step 9 can reuse this module.
- Packaging, which is step 8.

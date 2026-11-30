# The app slice: findings

From the session of 2026-11-16 that built [app-slice.md](app-slice.md) on branch `app-slice`. Rune at rev `0ca075619d116f8f6e0e3bc8ff815c72c636cac8` (not moved), wry 0.57.2, gtk 0.18.2, Rust 1.99.1, Fedora 42, X11 under i3, an NVIDIA RTX 5090 driving the screen.

## How the session ran the window

The first run opened the window on David's display (`:0`). i3 tiled it into the focused workspace, beside the browser there, so the screenshot caught the browser. When that window was killed, **David's X server crashed** (Xorg SIGSEGV in `nvidia_drv.so`, 16:32:39; Brave crashed in `libGLX_nvidia.so` at the same moment). The timing points at the app's Vulkan window on the NVIDIA driver going away. It was not proven: it happened once, and nothing was run on `:0` again to find out. **Xorg crashed again at 17:15:45, as the app's window opened.** David agreed to the window measure on the real display with each window moved to workspace `6:Slack`; the first release launch started at 17:15:45, David saw it open on `6:Slack`, and Xorg died that second (the same SIGSEGV in the NVIDIA driver, Chromium and Sunshine going down with it). The second launch found the restarted X server closed to it and exited, so exactly one launch reached the display. (The session at first said the run never started, going by a rejected tool call; the files the run left showed otherwise.) Both crashes came with the app's window on the NVIDIA display: one as it closed, one as it opened. The first was the task 1 build, which had **no web view**, so Rune's own window (wgpu on Vulkan, NVIDIA's driver) is implicated, not WebKit.

After that, every check ran on a display of the session's own: Xvfb `:77`, Vulkan limited to Mesa's software driver (lavapipe, `VK_ICD_FILENAMES`), WebKit on software GL, and later a private i3 on that display (its own config and socket), so the NVIDIA driver and David's screen were never touched again. Timings that involve drawing (the first frame) are from llvmpipe there, so they are not the real display's; see task 5.

## The Xorg crash

**What it is.** Seven Xorg crashes on this machine come from NVIDIA's X driver (`nvidia_drv.so`). Six end the same way, in Xorg's signal handler (`OsSigHandler`) entered from `nvidia_drv.so + 0x4daa34`. The seventh (18:42:27) was cut short in the dump, with the main thread inside the driver (`nvidia_drv.so + 0x4d9935`, in a DRM call). The one fuller trace (2026-11-07 09:14:06) shows the fault itself: Xorg's `FreePixmap`, called from NVIDIA's X driver. A pixmap is the off-screen buffer a GPU-drawn window presents through, so a window being made, moved or destroyed is where it would show.

| When | Xorg | What was happening |
|---|---|---|
| 2026-11-07 08:34:28 | 21.1.18 | Chrome windows opening and closing (no Rune code in the project yet) |
| 2026-11-07 09:14:06 | 21.1.18 | Chromium windows opening and closing |
| 2026-11-07 09:14:34 | 21.1.18 | the same, 28 s later |
| 2026-11-16 16:32:39 | 21.1.18 | the app's window closing (task 1 build, no web view) |
| 2026-11-16 17:15:45 | 21.1.18 | the app's window opening and moving to `6:Slack` |
| 2026-11-16 18:42:27 | 21.1.22 | the app on `:0` by the session's mistake (below), killed when its close did not land |
| 2026-11-16 19:59:48 | 21.1.22 | David's run of the app: a clean close |

Clients that went down with the server (Brave in `libGLX_nvidia.so`, Sunshine, Chromium) are consequences: a client dying because its server went away (`_XIOError`, then `exit`).

So it is **a fault in this machine's NVIDIA driver**, which Chromium triggered too: a client should not be able to crash the X server. It is not a Rune defect. The app triggers it readily: every time its window appeared on or left this display (4 of 4).

**The 18:42 crash was the session's mistake.** Testing `cycle-window.sh`, the session meant to run it on its private Xvfb. The reboot at 18:33 had emptied its scratchpad, so the file holding the Xvfb and software-rendering settings was gone, the command did not stop when it failed to load, and `DISPLAY` stayed `:0`: the app opened on David's display and Xorg crashed as it was killed. Since then every command the session runs on a display names it inline and first checks that it is a server the session started, and `run-nested.sh` carries its own settings.

**The stack, and what was ruled out.**

- **Xorg: ruled out.** `xorg-x11-server-Xorg` was 21.1.18-1.fc42 (installed 2025-08-23) under `xorg-x11-server-common` and `-Xvfb` at 21.1.22. David upgraded it to 21.1.22-1.fc42 and rebooted at 18:33 on 2026-11-16 (the running server's log reports 1.21.1.22). The crash happened again on 21.1.22 (18:42:27, and 19:59:48 on a clean close).
- **picom: ruled out** (by David, with the 19:59:48 run).
- **The NVIDIA driver 575.64.05 is what is left** (open kernel module, built 2025-07-18). The enabled repo (`rpmfusion-nonfree-nvidia-driver`, Fedora 42) has nothing newer: `dnf upgrade --assumeno 'akmod-nvidia*' 'xorg-x11-drv-nvidia*'` upgrades nothing. **580.159.03 exists for Fedora 42 in RPM Fusion's full nonfree updates repo: untested and not installed.** David is not changing the driver now.
- The `dnf install` of the build packages at 16:23 that day (webkit2gtk and gtk3 devel, 106 packages) changed no Mesa, Vulkan, libglvnd, Xorg or NVIDIA package, so it is an unlikely cause.

**The steps.** A cycle is: open the window, move it to `6:Slack`, keep it there three seconds, close it as i3 does (`app/scripts/cycle-window.sh`). One survival proves little, since Chromium opened and closed many windows on 2026-11-07 and crashed the server three times.

| # | Step | Result |
|---|---|---|
| 1 | The app on Xorg 21.1.22 | crashed (19:59:48, a clean close; and 18:42:27) |
| 2 | Five cycles of `vkcube`, then of Rune's `hello`, to tell any Vulkan window from Rune's | not run: no more app or GPU windows on `:0` for now |
| 3 | The NVIDIA driver 580.159.03 | not tried |

How step 2 would read, if it is run:

| Result | Meaning |
|---|---|
| `vkcube` crashes | Any Vulkan window does it: the driver, not Rune. |
| `vkcube` survives, `hello` crashes | Something Rune's window does triggers the driver bug: a report to Rune with the dumps. |
| Only the app crashes | The trigger is in the app's own window setup. Only the second crash had the web view's X window inside Rune's, so that is the next suspect. |

**Running the app by hand meanwhile: `app/scripts/run-nested.sh`.** It keeps the app's GPU work off the NVIDIA driver: Xephyr as one window on David's display (1600x1000, resizable, without glamor), a private i3 inside it, and the release app inside that, drawing in software (lavapipe through `VK_ICD_FILENAMES`, Mesa's software GL for WebKit). NVIDIA's X driver still handles Xephyr's one window, as it handles every window on the display, but Xephyr draws it with plain X images, no GPU. The app starts the site's process itself, as outside. Closing the Xephyr window, or Ctrl+C, stops all of it, and the site's process too when it was not running before. Checked inside the session's own Xvfb, never on `:0`: the page loads (`page loaded …/posts/long/` at 258 ms), typing reaches the page, the app maps lavapipe and no NVIDIA library, and closing the Xephyr window through an i3 leaves nothing running. Xephyr answers a window manager's close by destroying its window and running on, so the script watches the window, not the process.

**OpenGL instead of Vulkan, not possible as Rune is.** On Linux Rune builds wgpu with the `vulkan` feature only (`crates/rune/Cargo.toml`), so wgpu's OpenGL backend is not in the binary, and `RUNE_GPU_BACKEND` chooses only between wgpu and Rune's Metal backend. Untried, and a code change: the app depending on wgpu 30 with `gles` (Cargo would turn it on for Rune too), and `WGPU_ADAPTER_NAME` naming the GL adapter, which Rune's adapter pick honors across all backends; whether Rune's renderer runs on GL is unknown.

## Task 1: the window and the editor

- **Editing component.** Core `rune::text_input` (one multi-line field in a scroll viewport, as `long_note.rs`), not `rune_kit::TextArea`: it takes spans, scrolls a long note and needed nothing more.
- **The field's text is white by default**, whatever the theme; on a light theme the text vanished until `.color(theme.text)`, and the caret is white until `.caret(..)`.
- **Return does not report a change.** `on_submit` (which an editor needs so Return types a newline) does not fire `on_input_change`, so the app records that change itself. An app that keeps a document version off `on_input_change` alone loses every newline.
- **The closer** is done in the field's key handler on a typed space (native X11 delivers space as `Key::Text(" ")`), inside one `undo_group`, so the space and the closer are one undo step, as Neovim's keymap on space is. The plan had it "called after each change"; after the change the keystroke is already its own undo step, so it moved to the key. Neovim also treats parts that take nothing inside (`rubric/alone`) as no block; the slice ignores that notification, so such a line counts as an opener.
- **Spans** are made once per change and kept in the state, not in `view`, which runs more often.
- **A 0-wide field loses focus.** When the divider snaps to the left edge (page only), the writing is 0 wide and the field is blurred; it does not come back when the writing shows again. The divider's drag gives focus back to the editor (`Tx::focus`) when it ends with the writing showing.
- **Debug builds warn** that the field has no accessible name; it is labeled "Writing".

## Task 2: the page beside it

- **Attach approach A worked, first try**: GTK on a thread of its own (`gtk::init`, `build_as_child` on a raw Xlib handle rebuilt from the copied window id, `gtk::main`), commands through an `mpsc` channel drained on that thread. B was not tried.
- Commands are queued with `glib::idle_add_once`, not `MainContext::invoke`: `invoke` runs the function on the calling thread whenever that thread can take the default context (before `gtk::main` starts, for one), where the web view isn't.
- wry's X11 child path takes only an Xlib handle (`RawWindowHandle::Xlib`); the app turns an Xcb one into Xlib by its id.
- A window closed before the page's thread reaches `gtk::main` (WebKit still starting) would have hung the quit: `gtk::main_quit` does nothing before the loop runs. A close seen in the first commands now skips the loop (found in review; not reproduced in a window).
- One `Gdk-CRITICAL: _gdk_frame_clock_freeze: assertion 'GDK_IS_FRAME_CLOCK (clock)' failed` at attach, every run; nothing visible comes of it.
- The page pane is an empty element whose `on_layout` sends its rectangle times `cx.env().scale` (Rune has no scale on `Tx` or in `on_layout`, so the view captures it). At writing-only the web view is hidden rather than given a zero size.
- **Quitting: closing the app's one window runs `on_close`, not `on_quit`.** `on_quit`'s comment lists "the last window closing (in the windows still open)", which reads as running in the *other* windows, so with one window none runs it; the session took it to mean the last window too. Only seen on Linux. The web view is closed and its thread joined in `on_close`, which every close runs. Closed from i3, the process exits in about 50 ms and both WebKit processes go with it.
- Checked on Xvfb under the private i3: the page in the right pane; a drag of the divider resizes both and the page fills its pane; a window resize keeps the page in its pane; a link clicked in the page navigates (`page loaded …/posts/long/`), and a click in the editor then takes typing. X input focus stayed on Rune's window throughout, so the plan's fallback (setting X focus on a press in the writing) was not needed. David's i3 on the NVIDIA display is not the same thing: row 7 is David's.

## Task 3: the server

- The app is a plain LSP client of the server as it is (`bun src/cli.ts lsp --stub`, a bridge to the site's process). Nothing in `src/` changed. The bridge finds the site from `rootUri`, makes it absolute and starts the site's process (stub) when none runs.
- `initialize` is sent from a background thread and waited for there; `initialized`, `didOpen` and the first `rubric/cursor` follow through `AppHandle::update`, so the first frame never waits on Bun.
- Measured on Xvfb: the sentence typed was in `content/posts/long.md` **113 ms after the last key** (the server's 100 ms draw delay plus the rest).
- **A caret move is noticed late in `AppSpec::poll`.** Poll runs at the start of a frame, before that frame's input is applied, so each move was seen one frame late, and the last move before the app rested was not seen at all (Ctrl+Home sent nothing until the next key). The app checks the caret in `App::on_frame_drawn` instead and hands a move to the state through `update_if`. Rune has no hook for "the selection changed"; that would be the clean way.
- Each cursor line went to the relay at once and in order (a click, Ctrl+End, Ctrl+Home, then Down six times: 11, 210, 0, 1 to 6), and the page took the post's address from the first cursor (`page loaded …/posts/long/`), as the plan expects. The app maps no URLs.
- On close: `didClose`, `shutdown`, `exit`, stdin closed; the `rubric lsp` process was gone at once, the site's process stayed (it leaves a minute after its last client), and `rubric stop` ended it and Hugo.
- The headless runtime has no `AppSpec::poll` or window hooks, so a test calls what the hook would.

## Task 4: ghost text and accept

- The pick is a separate text element placed at the right edge of `cx.caret("editor")`, in the editor's own style, dimmed. On a one-line words line it sits on the same baseline as the words (screenshot checked). Rune has no inline virtual text; on a words line long enough to wrap, the pick would hang past the column's edge (not tried; row 8 is David's).
- The view reads the caret only while a pick is showing, so it doesn't re-run on every caret move otherwise.
- `accept` mirrors Neovim: `insertText` at its range, then the pin's whole line, then `drop`, all in one `undo_group` of `set_selection` and `insert`. One Ctrl+Z brings the words back, and the pick shows again.
- An answer counts only for the request asked last, at the document version and line it was asked about; any change or a caret leaving the line clears the pick. A pick whose pin carries `build` or `change` shows, and Tab does nothing on it.
- A question counts as open only until its answer arrives, so a caret that leaves the words line and comes back to its end asks again (found in review: the pick otherwise stayed away until the next edit).
- `connected` asks too, so a post opened with the caret on a words line gets its pick (found by a test: the first answer was otherwise never asked for).
- Checked on Xvfb with the stub: `::: a quote` typed on a new empty line left an opener and a closer, the dimmed `→ quote` after the caret, Tab made the line `::: quote` and `content/posts/long.md` held `{{< quote >}}…{{< /quote >}}`; Tab on a plain line changed nothing and the next key typed in the editor.
- Not tested: whether the pick element can take a click. A plain text element has no handlers and isn't selectable, and Rune's `element_at` reports the drawn element, not the one a press would reach, so a test could not tell. A click past a line's end lands the caret at that end either way.

## Task 5: the numbers

Release builds. The typing and spans numbers are headless (`app/src/bin/typing.rs`, `cargo run --release --manifest-path app/Cargo.toml --features bench --bin typing`), so they are this machine's CPU and nothing else, as Rune's `long_note` measures; they leave out GPU upload and presenting. The window numbers were taken on the session's Xvfb with software Vulkan (llvmpipe), after the crash, and are marked so: the real display's are not taken yet (see the end of this section). The post is `sites/app-slice/pages/posts/long.md`: 3,808 words, 19,344 bytes, 210 lines.

| What | Budget | Measured | |
|---|---|---|---|
| One typed character, spans on: CPU of the input and the frame that commits it, 60 keys, three runs | p95 4 ms | p95 0.10 to 0.13 ms at the start, 0.20 to 0.21 ms in the middle, 0.10 ms at the end (medians 0.09 to 0.19 ms) | met, by about 20 times |
| `markdown::spans` over the whole post, 100 runs | median 1 ms | median 0.007 ms | met |
| Process start to the first frame of the real window (`RUNE_READY_DIR` `ready_ms`), 10 runs | 150 ms | median 160 ms (150 to 160; Rune writes it in steps of 10), **on llvmpipe**; one cold run wrote no file in time | missed by 10 ms in software; real GPU not measured |
| Top of `main` to the first `page loaded`, site's process already running, 10 runs | 1,000 ms | median 187 ms (183 to 193) for the site's root; the post itself, after the first cursor, median 235 ms (231 to 246); on Xvfb | met |
| Idle CPU, window open, nothing happening, `top` over 30 s | under 1% | app 0.0%, WebKitWebProcess 0.0%, WebKitNetworkProcess 0.0%, the `rubric lsp` bridge 0.1%; on Xvfb | met |
| Resident memory with the post and the page open | recorded | app 216 MB (on llvmpipe, which keeps its own buffers in the process), WebKitWebProcess 148 MB, WebKitNetworkProcess 85 MB, the bridge 41 MB; the site's process and Hugo are shared with any editor and not counted | |

The page time includes starting Bun for `rubric lsp`, `initialize`, `rubric/serving` and WebKit's load; the web view itself starts at once with `about:blank`, in parallel with the server. No budget was missed by a design choice, so the hour for one pass was not needed.

**Still to measure, on the real display, with David's go:** `ready_ms` and the page time on the NVIDIA screen, idle CPU and memory there, and whether closing the window crashes Xorg again. `app/scripts/measure-window.sh` is the method: ten launches with `RUNE_READY_DIR`, each closed through i3 and waited for (the site's process running first, as its header says).

## Not tried

- **The real display after the crash.** The numbers above that draw are software-rendered.
- **macOS**: not built or run here; see "On the Mac".
- **Wayland**: wry attaches a child web view on X11 only, and Fedora's default session is Wayland. A known gap, as the plan says.
- **IME** (no input method was set up), **HiDPI** (Xvfb ran at scale 1; this screen's real scale was not tried), a words line long enough to wrap with its pick showing, and the hold-a-key row (A3).
- Approach B (GTK on the UI thread): A worked first, so B was not built.

## On the Mac

The app builds for macOS without the page: the web view is fenced to Linux (`#[cfg(target_os = "linux")]`), and elsewhere the window gives no X11 id, so the page is never attached: the app prints `page: the web view attaches to an X11 window only, for now` and runs with the editor and the server. That build was **not compiled here** (no macOS target); it is the first thing to check.

To build and run it there:

1. Rust 1.99.1 through rustup (the `app/rust-toolchain.toml` picks it), Bun, and the repo on the `app-slice` branch.
2. `cargo test --manifest-path app/Cargo.toml` (the first Rune build is long), then `cargo test --manifest-path app/Cargo.toml -- --ignored` for the one against the real stub server.
3. `cargo run --release --manifest-path app/Cargo.toml -- sites/app-slice/pages/posts/long.md`, and the rows of section A in `testing/TESTING.md`.
4. Then write the Mac `Page::attach`: wry's `build_as_child` with Rune's AppKit handle (`RawWindowHandle::AppKit`), on the main thread (AppKit requires it, and Rune's loop is AppKit's, so there is no second loop to run): build it in `on_window`, and carry out `PageCmd`s in an `AppHandle::update` instead of on a thread. That is the plan's approach B without the pumping, and the Mac's half of the verdict.

What is Linux-only today:

- `app/src/page.rs`'s `linux` module: GTK on its own thread, `gtk::init`, `glib::idle_add_once`, the Xlib handle rebuilt from the window id.
- `x11_id` in `app/src/main.rs`, which gives `None` elsewhere, so the page isn't attached.
- The `gtk` dependency (Linux-only in `Cargo.toml`); wry itself is cross-platform.
- The session's way of looking at the window: Xvfb, a private i3, `xdotool`, `maim`, software Vulkan.
- Not checked: whether Rubric's own site process (its socket under `$XDG_RUNTIME_DIR`) runs as is on macOS.

## The verdict: go on what the slice measured; on this machine, held until the driver question is settled

The slice asked whether Rune can be the shell, the window and the editor, with the page in a system web view beside it. Everything the slice built works, and the numbers it could take are far inside the budgets. The two desktop crashes on this machine are **not a Rune defect**: they are a fault in this machine's Xorg and NVIDIA stack ("The Xorg crash" above), which Chromium set off three times before Rune was here. But the app sets it off readily (2 of 2), and an app that takes a writer's desktop down is not shippable whoever is at fault, so on Linux with NVIDIA it stays open until the driver question is settled.

What would make it a go without conditions:

1. **The driver question.** The X server is ruled out; the NVIDIA driver 575.64.05 is what is left. A newer driver (580.159.03) not crashing on the app's window, or `vkcube` crashing as readily as the app does, would settle that it is not Rune's to fix.
2. **The real display**, once it holds: A14 (the app at least as immediate as Neovim) and the first frame under 150 ms on the GPU (160 ms in software).
3. **The Mac attach.** The Mac is the other half of the shell, and Wayland is a gap on Linux either way. A Mac where all of this holds would make Rune a go there whatever the Linux crash turns out to be.

What the slice shows apart from the crash:


- **Speed.** A keystroke costs 0.1 to 0.2 ms of CPU in a 3,800-word styled post, against 4 ms allowed; the whole-post Markdown pass is 7 µs; idle is 0%. Nothing in the editor waits on the web view, which has a thread and a GTK loop of its own.
- **The web view fits.** Approach A worked first time; the page follows the pane through drags, snaps and resizes, and focus comes back to the editor after a click in the page (under i3 on Xvfb).
- **Little reaching around Rune.** The app uses Rune's public API throughout. The one raw handle is the documented `with_raw_handle` for the window id.

What it cost, all worked around in a line or two, and worth sending to Rune:

- `on_quit`'s comment is easy to read as running when an app's only window closes; it does not (`on_close` does). A doc question to ask, not a bug to report.
- `AppSpec::poll` runs before a frame's input, so a caret move is noticed a frame late, or not at all when the app then rests; there is no hook for "the selection changed" (the app reads it in `on_frame_drawn`).
- `on_submit` does not report a change, so a Return is missed by code that counts changes in `on_input_change`.
- A `text_input`'s text and caret are white by default, whatever the theme.
- A field laid out 0 wide loses focus for good.
- No inline virtual text: the pick is a separate element at the caret, which will not follow a wrap.

The plan asked the findings for no recommendation; the brief for this session (`reference/next-session-app-slice.md`) asked for a go or no-go with reasons, and that later brief is what this follows.

## Rubric's own code: found, not changed

- `rubric <relative site>` (`src/cli.ts`) keeps the root relative; Hugo, run inside the site, resolves it again and fails (`failed to open dir ".../sites/app-slice/sites/app-slice"`). The socket's name is a hash of the root as given, so a relative and an absolute path also make two processes for one site. The session passed absolute paths.
- The catalog is no longer found from `themesDir` in the site's `hugo.toml` (step 8 writes `.rubric/hugo.toml`, and the universal catalog is the default), so a copy of a site needs no rewriting; the slice plan predates that.
- A post with no front matter stops Hugo. The first thing in its `content/` file is `{{< rubric-line 0 >}}`, and Hugo reads a file that starts with `{` as JSON front matter (`unmarshal failed: invalid character '{'`). Found in slice 2 with a three-line test post; the session used the sample post, which has front matter.

## Slice 2: a menu and a new part

The plan is [app-slice-2.md](app-slice-2.md), built 2026-11-19 on branch `app-slice-2` and on `main` since 2026-11-20 (PR #9), after David ran section B of `testing/TESTING.md` in the nested window and had no notes. The next slice is [app-slice-3.md](app-slice-3.md). Tab on a `::: new: words` line opens a menu at the caret; the menu drafts, keeps, rerolls (with notes) and cancels; a line under the writing says where the draft is. Every check ran with the stub: no Jev call, no real draft, and "Every theme" was never sent. Windows ran on the session's Xvfb `:77` with lavapipe and its own i3, on a copy of the site in a temporary folder.

### The question: can Rune carry the app's menus?

Yes for a list at the caret; with three things the app does itself.

| What the menu needs | `rune_kit::PopupList` | Done instead |
|---|---|---|
| A list at the caret that takes no focus | Yes: anchored to a keyed element, `active` set from the app's state, so the editor keeps the caret and its key handler moves the row | An invisible 1-point element placed at the caret's rectangle (`Cx::caret`) is the anchor |
| A row chosen by a press, lit under the pointer | Yes (`on_choose`, `on_active`) | |
| To stay inside the writing pane | No: `anchored_fit` flips and clamps against the window, and the page is a native window over the right of it | `menu::place` chooses the side, the left edge and the width from the caret's and the pane's rectangles, and the anchor is put there. A caret's line scrolled out of the pane hangs the menu from the pane's nearest edge |
| A title | No | A first row that cannot be chosen (`disabled`), which Rune draws at half strength. A long one ("Draft failed: the harness could not run (stub)") is cut at the menu's 300 points |
| A line of text (a reroll's notes) | No | `popover::raised` and `popover::anchored` around a real `text_input` that takes the focus; Return gives it back to the editor |
| To close on a press outside | Its scrim (`on_close`) was not used | The menu closes when the caret moves or the text changes. A press on the page or the divider leaves it open |

What fought:

- `Cx::caret("editor")` is none while another field has the focus, so the notes field had no caret to hang from. The anchor reports where it was laid out (`on_layout`), and that is used then.
- Nothing ticks while the app rests, as found before. A parked thread wakes the app once a second while a draft runs or a line about something that just happened shows, and parks again.
- In the headless `Runtime`, state changed outside `update` does not run the view again; the tests deliver the server's messages through `rt.update`.
- `tx.focus("notes")` for a field the same change creates worked.

### The status line

One line under the writing, 28 points, for the line the caret is on: `+ Tab drafts a part`, `◐ drafting 3 s`, `◆ tide-clock drafted · settings pace · Tab keep, reroll, cancel`, `✗ draft failed · Tab retries`; and for 4 s, something that happened elsewhere or just now (`✓ tide-clock kept`, a draft finished on another line, the server's error). The `new:` line itself is gray with nothing drafted, blue while drafting and when ready, orange when failed.

It works and it is far from the eye: the caret is mid-pane and the line is at the bottom. Under the line, as in Neovim, needs a line that is not in the text, which Rune lacks. David's rows B1 and B3 decide whether it is enough.

### The numbers

Release builds. The first three are headless (`app/src/bin/typing.rs`); the rest are the real window on Xvfb, drawn by llvmpipe.

| Budget | Limit | Measured | |
|---|---|---|---|
| One typed character with the menu code in | p95 4 ms | p95 0.24 ms at the start, 0.24 ms in the middle, 0.13 ms at the end; 0.15 ms on a `new:` line with the status line drawn | met; the first slice had 0.13, 0.21 and 0.10 |
| The view's answer to the frame that draws the menu | | median 1.47 ms, p95 1.51 ms | |
| A key in the open menu to its frame | one frame | median 0.08 ms, p95 0.09 ms | met |
| Tab to the menu drawn, stub, 12 times on one line | 50 ms | 5.3 to 7.1 ms after the first; the first 360 ms | met after the first |
| Idle, 10 s each: just opened, caret in the writing, on a `new:` line, menu open, menu closed | under 1% CPU | 0.0 to 0.3% | met |
| While a draft runs | under 1% CPU | not measurable as written: the stub's slowest draft takes 1 s. The second after a choice costs about 3 CPU-seconds on llvmpipe's 16 threads (the menu's exit drawn in software), then 0 to 1% a second while the ticker runs | see below |

- **The first Tab on a line waits for the server**, not the app: `look` asks what the site has near the words and waits up to 700 ms for it (`NEAR_WAIT_MS`), 360 ms with the stub. Later Tabs on the line are answered from its cache. Neovim's menu waits the same.
- **The burst after a choice** is every frame of the menu's exit rasterized on all cores. It says nothing about the GPU path; the native run should watch for it (row B12).

### What differs from the plan

- `menu::place` gives `Place { side, x, y, width }`, not `(Side, f32)`: the left edge and the line it hangs from are the app's to choose too.
- The notes are `State::notes`, a `TextEdit` beside the menu, and `Kind::Notes` holds nothing: Rune's field needs a `&mut TextEdit` that is always there.
- Tab on the offer of a new part (`→ draft a new part` after words nothing fits) makes the line a `new:` line and opens its menu, as Neovim's accept does. The first slice left that Tab doing nothing.
- Esc closes a menu; only the list of similar parts and the notes go back to the menu before, as in Neovim.
- Keys held with Shift or Alt are the editor's too (Shift+Down selects), not only Ctrl and Cmd.
- The server's diagnostics name the post by a URI that escapes fewer characters than the app's (`(`, `)`, `'`, `+`, `@`, `,` stay as they are), so the two are compared unescaped. The review found it; without it a post under a path such as `~/Blog (old)/` got no status at all.

### Not tried

- A real draft (`LIVE=1`, David's row B13).
- Similar parts in the window. The stub does say what is near (`::: new: a quote from the keeper` gives `quote`), and the look, the peek and `use` pass against the real stub server in `app/tests/server.rs`; the list on screen is David's row B14.
- A keep or cancel answered while the notes field has the focus closes the field without handing the focus back to the editor (the review's guess, not reproduced); a click in the writing restores it.
- "Every theme" (row B11): the request is tested headless; nothing sent it to a server.
- A draft longer than a second: the seconds counting up past 1, Stop, and "Keep" on a draft still shown while another is made.
- The menu on the real display, HiDPI, and a menu longer than the pane is tall.

## The native run on Omarchy (2026-11-22)

David moved to Omarchy: Arch, Hyprland 0.56.2 on Wayland, the same RTX 5090 with NVIDIA's open driver 615.78.08, XWayland 24.1.14, WebKitGTK 2.54.1, Rust 1.100. No Xorg server draws the desktop, so the crash above has nothing to happen in.

- **The window opens natively and nothing crashes.** David ran the release app on his desktop, through XWayland. The 75 tests and the two against the stub server pass here.
- **The app runs as an X11 program.** The page attaches to an X11 window only, so under Wayland the app has to take XWayland: `main` drops `WAYLAND_DISPLAY` and sets `GDK_BACKEND=x11` before anything starts (`x11_session`).
- **The page was black** until `WEBKIT_DISABLE_DMABUF_RENDERER=1`: WebKit's DMABUF renderer on NVIDIA's driver. The server and Hugo were serving the post the whole time. `main` sets it unless the environment already has it. It is set on every GPU, not only NVIDIA's; what it costs elsewhere is not measured.
- **Typing is instant in the editor; the page is what lags** (David, row A2, 2026-11-22). Measured from Rune's frame log (`--features bench`, `RUNE_FRAME_LOG`), 394 typed characters on the 100 Hz monitor: a key to the frame handed to the driver is 0.84 ms at the median and 1.0 ms at p95. Without the page (`RUBRIC_NO_PAGE=1`) David feels no delay.
- **Where the page's delay is**, measured with no window (an edit sent to the stub server, 24 times at random intervals): the server writes `content/` 102 ms after the edit (its draw pause, `drawMs` in `workspace.ts`, which starts again with every key), and Hugo says the page is rebuilt 40 to 500 ms after that, 383 ms on average. Hugo's own rebuild is 2 to 3 ms (`.rubric/logs/site.log`); the rest is its file watcher, which gathers changes and acts on a 500 ms tick, with no flag to change it. So the page shows a change 150 to 600 ms after typing pauses, and nothing while it goes on. This is the server's path, the same under Neovim; nothing in it is Rune's or the web view's.

## Slice 3: the designed menus

The plan is [app-slice-3.md](app-slice-3.md), built on branch `slice-3`. Nothing here called Jev or drafted for real.

### Sitting 1 (2026-11-25): the look and the panel

- **A named family resolves to compiled-in bytes.** `AppSpec.fonts` takes Instrument Sans, Literata and JetBrains Mono (`app/fonts/`, about 2.6 MB), and `Family::Named("Literata")` on the writing field finds Literata: it measures differently from the sans, and a name that is not there measures as the sans (`fonts::tests`). A headless render (`--snap`, debug build) shows the writing in Literata and the bars in Instrument Sans.
- **The editor cannot say where a line is.** Rune's field reports the caret's rectangle (`Cx::caret`) and the selection's boxes (`Cx::selection_rects`, for `El::selectable` text), and nothing for any other line. Span decorations (`span_ring`, `TextHighlight`) draw around a line's glyphs, not at its left edge or its right end. So the `new:` line's edge and label are not drawn; the status line carries them, and the line's `:::` keeps the draft's color.
- **What the panel needed that Rune lacks**: a place for a panel that stays inside the writing pane and puts a second one beside the first at its row (`panel::place`, as `menu::place` did for slice 2), and segments that look like the design's (drawn from `row` and `el`; `rune_kit::SegmentedControl` draws its own fill and shadow).
- **Colors change on springs** unless told otherwise: a theme drawn while moving in the list faded over several frames until the panel's changes were made with `Tx::color_motion(Spring::NONE)`.
- **Typing** (release, `src/bin/typing.rs`, with the fonts compiled in): p95 0.15 ms at the start, 0.32 ms in the middle, 0.14 ms at the end, against 4 ms.
- **Not seen by anyone**: the app in a real window with the new look, the list of themes on screen, the pointer over its rows, and a writer's theme file. Those are rows C1 to C6 of `testing/TESTING.md`.
- **A stub server test fails on `main` too**: `a_new_part_is_drafted_rerolled_kept_and_cancelled_with_the_stub` asserts that `sites/app-slice/parts` does not exist, and `sites/app-slice/parts/tide-clock/` is tracked (it came in with 499bfe5). Not changed here.

### Sitting 2 (2026-11-25): the review's fixes, the draft menus, the server's two requests

- **A still pointer took a row.** Rune refreshes hover on every build, so `on_hover_change` fired for the row a panel opened or scrolled under; the list of themes drew Fjord the moment it opened under a resting pointer. Rows now take the focus from `on_pointer_move`, which only a moving pointer sends (`a_still_pointer_under_the_theme_list_chooses_nothing`).
- **A press in a panel took the keys from the writing.** Rune focuses on press; the panel hands the focus back unless the row is a field.
- **The draft menus are panels**, and `menu.rs`, its `PopupList` and the separate notes field are gone. The tests drive every panel by keys and the chip by a press; nothing was seen on a screen.
- **Not seen by anyone**: the panels on screen, the drafter's panel with real tools (the tests answer for the server), a real draft, the seconds counting in the panel's heading, and how `rubric/parts` with words feels against real Jev. Rows C7 to C16 of `testing/TESTING.md`.

### Sitting 3 (2026-11-25): the review's fixes, a placed part, insert

- **The review's two fixes.** A tool that is not installed is drawn dim, passed over by the keys and dead to a press (`Item::off`, `a_tool_that_is_not_installed_cannot_be_chosen`, which fails without it). `rubric/part` with `set` already took a text and a number setting and refused a number that is none; the new test (`a text and a number setting are set…` in `test/part-request.test.ts`) pins it and needed no change to the server.
- **The editor's right-click.** An app's `on_secondary_press` on the field comes before Rune's own field menu (`runtime/input/secondary.rs`: "a field with its own `on_secondary_press` shows that instead"), so the menu could be turned off. But Rune gives the app no way to know where in the text the press landed: the press does not move the caret, and nothing maps a point to a byte (`field_menu` does it with a private `hit`). A right-click could only open the caret's line's menu, wherever it was pressed. So the menus open with Tab only, and the right-click is still Rune's Cut, Copy, Paste. What Rune needs: the text position under a secondary press, or the press placing the caret first, as its own menu does.
- **The server, three additions** (`workspace.ts`): `rubric/part` answers the block's `close`, so Remove takes the closer and keeps the writing; `rubric/parts` marks a part that takes nothing inside (`empty`), so Insert writes no closer for it; and `rubric/peek` also draws a part on an empty line (with its closer) and on a line of words, for Insert part… and the words menu. While such a part is drawn, the notes and starters stay those of the text, so no line moves under the writer.
- **One field at a time.** Rune's `text_input` edits one `&mut TextEdit`, so a panel with several fields (Cite and the words) draws only the focused row as a field; the others show their value as text. A field taking the focus starts from its row's value, and text typed and left without Return is dropped.
- **A setting's change is sent one at a time**: a second while the first is on its way waits for its answer, so it is asked of the line as the first left it.
- **Insert part…'s pause is the window's clock.** The field's change sets a due time and `Tx::wake_after`; `AppSpec::poll` sends `rubric/parts` once it passes. The headless tests drive the same clock.

| Budget | Limit | Measured (release, headless; `cargo run --release --features bench --bin typing -- --server`) | |
|---|---|---|---|
| One typed character | p95 4 ms | p95 0.17 ms at the start, 0.24 ms in the middle, 0.13 ms at the end; 0.17 ms on a `new:` line | met |
| A key in an open menu to its frame | one frame | p95 0.08 ms | met |
| A `new:` line's menu: the answer to its frame | | p95 0.29 ms | |
| A part's menu: both answers to its frame | | p95 0.49 ms | |
| A segment's key, the server's line put in place, and the frame | one frame | p95 0.55 ms in the app; the stub server answers a `set` in 0.05 ms (p95 0.14 ms) | met |
| Tab to the menu: the stub server's two answers | 50 ms | 0.16 ms median, 0.31 ms p95, 4.2 ms the first time | met, without the window's frame |
| Tab to the menu drawn in a window | 50 ms | not measured | |
| Idle | under 1% CPU | not measured | |

The last two need a window. This machine has no Xvfb, and the session opens none on David's display. Started from a terminal, the release app prints `menu drawn N ms` for each Tab, the part's menu included.

- **Not seen by anyone**: every new panel on screen, the page drawing a part on an empty line, a real variant draft, `Add to every site` (never sent; it writes the catalog), Remove from site on anything but a temporary copy, and Cut, Copy and Paste from the menu (they send the key to the writing, untested). While a variant or a part's take drafts, the status line says nothing: it follows `new:` lines only. Rows C17 to C27 of `testing/TESTING.md`.

### Sitting 4 (2026-11-26): the review's fixes and David's live test of section C

- **The keyboard lost after crossing a part's menu (fcitx5 through XWayland).** Each time the highlight crossed a field row, the focus moved between the writing and the panel's field, two text inputs, and Rune resets the window's input method on every focus move (`runtime/input/focus.rs` sets `ime_reset`; `window/platform_sync.rs` then calls `set_ime_allowed(false)` and `set_ime_allowed(true)`). After enough of those fcitx5 stopped handing the app any key; with `XMODIFIERS=@im=none` it never happened. **For Rune:** a focus move from one text input to another need not turn the input method off and on; it could move the input area and keep it enabled. **The fix is in the app:** a field row reached by the keys or the pointer leaves the keys with the writing. The field gets them when it is typed on, given Return or pressed, and gives them back when it is left by Return, Esc, Up, Down or Tab. The first character is kept: a key (`Key::Text`) is typed into the field by the app, and text the input method commits to the writing (`Ime::Commit`, how fcitx5 sends every key) is taken back out by restoring the copy of the writing kept while the row had the focus (`look::typed_on_field`), with its undo history as it was. The headless tests show no focus moving across every row any number of times, and the first character arriving either way (`crossing_every_row_of_a_parts_menu_moves_no_focus`, `typing_on_a_field_row_keeps_the_first_character_as_a_key_or_a_commit`). They could not show the bug before either (4,000 random rounds kept the focus right), so **only David's window can confirm the fix**. `XMODIFIERS` is not set by the app: it would take the input method from writers who need it.
- **Tab in a panel moves, never chooses**, and Shift+Tab moves up.
- **A panel hangs from the left edge of its line's text**, under the line, placed when it opens. The line's offset from the writing field's top is kept (`state::Anchor`), so the caret moving along the line (a setting written) leaves the panel where it is, scrolling carries it with the line (`El::on_layout` reports the field after scrolling), and a resize, which wraps the text again, takes the place from the caret again.
- **The broken theme file that printed nothing.** `load` prints a line for every file it skips, and still does. A file that is not JSON was said, and one with no `theme` object was said (`no theme object`). Three cases said nothing: `{ "theme": {} }`, which resolved with every token falling back and was listed as a theme; a file with nonsense only in roles the app does not read (since sitting 2 only those roles are resolved); and a file not ending in `.json`, passed over unsaid. David's file was gone by this sitting, so which one it was is not known. Now a file with neither `background` nor `text` is skipped and said, and so is a file not ending in `.json`; hidden files (a Mac's `.DS_Store`) are passed over unsaid.
- **The two 52 ms Tabs** are not explained yet. The line now reads `menu drawn 52.5 ms: part, server 50.8 ms`: which menu, and how much of the time was the server's answering, so the next run can say where the time went.
- **The server lets go of a part looked at on a line** when its file's text changes or the file closes, and draws it only while the line is still empty or a line of words (`a part looked at on a line goes when the text changes or the file closes`, which fails without it). A failed take or variant of a placed part now carries its message, as a `new:` line's does.
- **The status line follows a part's take or new variant**: `Drafting` with `Stop`, `Ready` with `Keep`, failed with the reason and `Reroll`, the part and the change asked for as the fact ("Quote, torn edge"), with the same keys as a `new:` line.
- **Kept and Removed are said when the server has answered**: "Add to every site" and "Remove from site" say `Kept` or `Removed` on its answer, and `Failed` with the reason if it refuses.
- **Not seen by anyone**: all of the above on screen, above all the keyboard under fcitx5 (C37 to C39 and C42 of `testing/TESTING.md`), and `app/scripts/clean-test.sh`, which the session was not allowed to run.

### After sitting 4 (2026-11-26): the keyboard, traced

- **The keyboard was still lost after sitting 4.** `RUBRIC_APP_TRACE=<file>` (`app/src/trace.rs`) records every key a handler gets, every change of text and, after each frame, who has the keys and where the input method's area is. David's run: hundreds of arrow keys across a part's menu moved no focus and lost nothing; the focus went into the Cite field six times, and the sixth (Return on the row) was the last line of the trace. So it is the focus move itself, by chance, about one in six that run; sitting 4 made the moves few and did not end them.
- **The X11 input method is off on Linux** (`main.rs`, `x11_session`: `XMODIFIERS=@im=none` unless `RUBRIC_IME=1`). David's run of going in and out of the field with it passed. Composing (Chinese, Japanese, Korean) through fcitx or ibus does not work in the app on Linux until Rune is fixed; the Mac is not touched. Rune resets the same way when the window loses and regains the focus, which this covers too.
- **For Rune** (rev 0ca0756, winit 0.30.13, X11 through XWayland, fcitx5): every `FocusEffect::Moved` sets `ime_reset` (`runtime/input/focus.rs`), and `sync_platform` then calls `set_ime_allowed(false)` and `set_ime_allowed(true)` (`window/platform_sync.rs`); so does `WindowEvent::Focused` (`window/events.rs`). After some of those the window gets no key events, the pointer still working. A move from one text input to another could keep the input method allowed and only cancel the composition and move its area.
- The server's own `RUBRIC_TRACE` (every text it holds) is another switch; the app's is named apart from it because the site's process inherits the app's environment.

### Sitting 5 (2026-11-26): the page's process dies

- **What David found.** Moving onto `audio` in Insert part… killed the page: `WebKitWebProcess` aborted as GStreamer said `autoaudiosink not found`, on a machine with `gstreamer` and no `gst-plugins-base` or `gst-plugins-good`. The core's frames are not symbolized, so the audio sink as the cause is inferred.
- **What the app does now.** The web view's `web-process-terminated` (`page.rs`, on the GTK thread) reaches the state. The first death turns `enable-media` and `enable-webaudio` off in the view's settings and loads its address again, and the status line says `Page restarted`, `audio and video off` for 4 s. A second death within 10 s of that leaves the page stopped: `Page stopped` stays in the failed color with `Reload` (Ctrl+Shift+R), which loads it again with media still off. Media stays off for the rest of the run and nothing is written; a run whose page never dies never turns it off. The headless tests cover the state's part (`a_death_turns_media_off_and_loads_the_page_once_again`, `a_second_death_soon_after_stops_and_offers_reload`, `reload_asks_the_page_to_load`, `a_death_long_after_the_restart_restarts_again`).
- **Not known until David's window says:** whether a page with `::: audio` and one with `::: video` load with media off on a machine without the plugins (C68 to C73 of `testing/TESTING.md`), and whether the signal fires for this abort at all. No one has seen any of it run: the view's part needs a window. C74 kills the web process by hand, which assumes it is the app's child (WebKitGTK 4.1 runs it without its sandbox unless asked).

### Sitting 6 (2026-11-26): names, the theme list, Insert part… and starters

- **Themes with one mode.** A theme has one mode when its tokens come out the same in light and dark, and that mode is light when its writing pane is more light than dark. Besides the design's four (Paper and Sepia light, Ink and Fjord dark), five of OpenCode's have only a dark half: Aura, Ayu, Catppuccin Frappé, Catppuccin Macchiato and Night Owl. In the list each is dimmed in the mode it lacks, passed over by the keys and dead to a press. The test is the tokens, not the file's shape, so a writer's file with a `{dark, light}` pair that gives the same color twice also counts as one mode.
- **The list of themes wraps**, and only that list (`Panel::wraps`).
- **The names.** A take or variant being drafted, ready or failed is thrown away with `Cancel`, as a `new:` line's draft is; a kept variant's line goes back to the catalog's part with `Revert to original`. `Own` reads `Custom` everywhere the app shows it (one constant, `draft::CUSTOM`): a part's heading, the group in Insert part…, a theme file of the writer's, `added to Custom parts`, and the note in Similar parts. Neovim still says what it said: the plan keeps it out of this slice.
- **Insert part… lists groups.** With no words, the list under the field is each group with its count (`Custom (N)` first when the site has parts of its own), each opening its parts beside it on Return or Right; moving there draws the part on the line, Return puts it there, Left or Esc goes back. With words it is the flat ranked list as before, with no second panel. The list now takes the place of the first menu (Insert part…, New part…, Cut, Copy, Paste) instead of opening beside it, so the group's parts are the second panel; the app's stack holds two.
- **A list is at most twelve rows tall** (the list of themes, Insert part… with or without words, a group's parts, Similar parts, Takes): its field or heading stays put and the rows under it scroll, with Rune's kit scroll bar (`rune_kit::scroll_bar`, drawn while the list overflows unless the system asks for overlay bars). A list with less room than that under its line goes above it before it is cut, as every panel already did.
- **Starters.** `quote`, `callout`, `sidenote` and `section` have one now, so every part in a group has one but the four that take nothing inside (`divider`, `contents`, `post-list`, `contact-form`). A part's `body` is not in anything Jev is sent (`src/core/questions.ts` sends a part's description and settings), so the catalog's version stays 13. The page already drew a looked-at part's starter: `rubric/peek` writes the part and its closer on the line and the live preview fills an empty block with its starter. It does so only where the preview puts a marker, which is a block with a blank line above it, the same rule as for a part placed by hand. On an empty line straight under a paragraph, neither shows a starter.
- **Not seen by anyone**: all of the above on screen, above all the scroll bar (whether it shows on David's system without the pointer over it), the dimmed rows' color in each theme, the list above its line near the window's bottom, and a group's parts beside the groups in a narrow pane. Rows C77 to C96 of `testing/TESTING.md`, and the rewritten C9 to C12, C14, C18, C50, C52, C53, C56, C61 to C63 and C68.

### After sitting 6 (2026-11-26): the page stopped following the writing

- **What David saw.** In his run of section C the page stopped drawing new writing while it still scrolled with the caret. Looked at while it ran (by Gemini Neon in Antigravity, which also made the change): the server's text, `content/`, Hugo's rebuild and the page's address were all current, Hugo's live reload socket was open and delivering, and `location.reload()` was never called. Reload in the web view brought it back.
- **The cause is not proved.** Either a `fetch` of the page that never came back, which left `rubric-live.js` waiting for good (`running` stayed true, so every later change was taken and dropped), or WebKit no longer handing the page the live reload's messages. It has not been made to happen again.
- **What changed.** `rubric-live.js`: a fetch of the page ends after 3 s, and that or any failure reloads the page and says why (`console.warn`, and in the app a `page: …` line on stderr through the web view's `ipc`). The site's process reads Hugo's `Built in` and `Total in` lines and sends each finished build down the relay the caret already uses (`{ built: n }`, the latest again to a page as it connects), and the page draws on that; Hugo's own live reload still draws when the relay is not there, and waits 60 ms for the relay when it is. In David's log every rebuild printed its line (1,805 lines for 1,774 rebuilds).
- **Not measured**: what the second way costs the page in time. The relay's word and the live reload's arrive within a few milliseconds of each other and the first one draws, so it should cost nothing; `scripts/pause.ts` and the plan's "A faster page, to consider" are where to look if the page feels slower.
- **Still open**: on a fresh start, the first Insert part… drew no part in the page; the second did, and so did the first after a restart.

### Sitting 7 (2026-11-26): one-line ghost text and Insert part…'s search

- **One-line ghost text.** `ghost::line` takes `pick.show` up to its first newline (trimming any trailing `\r`), and `lib.rs` draws only that line in the `ghost` element so a part's starter body no longer lies over the closing `:::` or the writing below. `ghost::accept` is unchanged, so Tab still inserts the full starter body (`a_pick_with_a_starter_draws_one_line_and_tab_puts_the_starter_in`).
- **Insert part…'s instant search.** `Insert` keeps the full catalog from the empty `rubric/parts` answer in `Insert.all`. Each keystroke runs `insert::find` in three tiers (name starts with query, name holds query, a description word starts with query, matching both catalog and readable names case-insensitively and keeping the server's order within each tier). When local search finds anything, or when the field is emptied back to groups, the panel updates in the same frame with no pause and no server request, cancelling the timer and dropping the answer of any in-flight `rubric/parts` call. When nothing matches locally, the previous rows clear at once and `rubric/parts` is asked after the 250 ms pause as before (`insert_part_finds_by_name_and_description_at_once_and_asks_server_only_when_empty`, `return_in_insert_part_field_takes_the_first_found_part`).
- **Two earlier headless tests updated.** `typing_in_insert_part_asks_once_after_the_pause_and_drops_older_answers` and `a_long_list_keeps_its_field_in_place_while_its_rows_scroll` typed `"ste"`/`"step"` and `"p"` against `catalog()`, which now match `steps` locally without asking the server; both now type words not in `catalog()` (`"xyz"`/`"xyzw"` and `"z"`) so they continue to exercise debounce, stale-answer dropping, and scrolling on server answers.
- **Not seen by anyone**: both changes in a real window — one-line ghost text on `::: three numbered steps` above a paragraph, instant name and description matching in `Insert part…`, and the server fallback on unfound words (C64 and C97 to C100 of `testing/TESTING.md`).

## The move to Rune `41cfc07`

Built 2026-11-26 on branch `rune-move` off `main`, from [app-rune-move.md](app-rune-move.md). Moved `app/Cargo.toml` from Rune `0ca075619d116f8f6e0e3bc8ff815c72c636cac8` (2026-11-13) to `41cfc073ca5845f1d689a41535d796f37a8f7eba` (2026-11-26) with all eight `[patch.crates-io]` entries from Rune's root `Cargo.toml` (`winit`, `sctk-adwaita`, `parley_engine`, `wgpu-hal`, `naga`, `accesskit_windows`, `accesskit_macos`, `accesskit_atspi_common`). After tracing the ~30× typing regression to Rune commit `09569ff2` and filing the issue on `github.com/anomalyco/rune`, the pin was pointed to fork `https://github.com/lennox-davidlevy/rune` at `ac6b4825f51e13f35628759255f644a8b411e9dc` (branch `rubric-41cfc07-fix`, which is `41cfc07` plus the one-line revert of `09569ff2` at `crates/rune-text/src/paragraphs.rs:912`) so `main` runs at full speed until upstream merges a fix. Nothing in `app/src/` or `app/tests/` changed; no new features were built.

### What changed in Rune that the app met

- **Zero code changes in `app/src/` or `app/tests/`.** Although Rune split internal crates (`rune-core`, `rune-edit`, `rune-text`, `rune-gpu`, `rune-motion`, `rune-image`, `rune-media`, `rune-spell`, `rune-highlights`, `rune-tiny-skia-path`) and reorganized files, every public name and signature `rubric-app` uses from `rune` and `rune-kit` remained compatible. Both `cargo check --tests --features bench` and the full test suite compiled and passed without editing any Rust source file or test.
- **`naga` and `wgpu` versions in `Cargo.lock`.** On the first `cargo fetch`, Cargo warned that `patch naga v30.0.1` was unused because `app/Cargo.lock` still held `wgpu`/`naga` `30.0.2` from crates.io. Updating `naga` and the `wgpu` crates (`wgpu`, `wgpu-core`, `wgpu-core-deps-windows-linux-android`, `wgpu-naga-bridge`, `wgpu-types`, `naga-types`) to `30.0.1` aligns the whole graphics stack with Rune's `Cargo.lock` and clears the unused-patch warning.
- **Pin verification.** Rune's `scripts/check_rune_pins.py --rune-manifest <rune>/Cargo.toml --manifest app/Cargo.toml --lock app/Cargo.lock` exited 0 and reported `Rune pins agree`.
- **Tests.** Before and after: `cargo test` passed 160 tests (89 unit in `src/lib.rs`, 71 headless in `tests/headless.rs`, 3 ignored); `cargo test -- --ignored` passed all 3 stub-server tests in `tests/server.rs`; `bun run typecheck` and `bun test test/part-request.test.ts test/site-process.test.ts test/live.test.ts` (21 tests) passed.

### Numbers before and after

Release builds on a quiet machine (`cargo clean && cargo build --release`, then `./target/release/typing --server`, post `sites/app-slice/pages/posts/long.md`, 19,937 bytes, 3,933 words, 218 lines).

| Metric | Budget | Before (`0ca0756`) | Stock `41cfc07` | Fork `ac6b4825` (1-line revert) | Status |
|---|---|---|---|---|---|
| `cargo test` / `-- --ignored` | all pass | 160 passed / 3 passed | 160 passed / 3 passed | 160 passed / 3 passed | met |
| Clean release build time | recorded | 46.8 s | 48.8 s | 48.8 s | +2.0 s |
| Release binary size (`rubric-app`) | recorded | 44,116,944 B (42.1 MiB) | 49,567,520 B (47.3 MiB) | 49,516,072 B (47.2 MiB) | +5.1 MiB |
| `markdown::spans` (100 runs, wall) | median 1 ms | median 0.0070 ms, p95 0.0072 ms | median 0.0066 ms, p95 0.0069 ms | median 0.0066 ms, p95 0.0069 ms | met |
| One typed char at start (`type_start`, CPU) | p95 4 ms | median 0.14 ms, p95 0.15 ms | median 4.87 ms, p95 5.02 ms | median 0.15 ms, p95 0.16 ms | **met** (was 33× slower) |
| One typed char in middle (`type_mid`, CPU) | p95 4 ms | median 0.24 ms, p95 0.29 ms | median 4.08 ms, p95 4.18 ms | median 0.25 ms, p95 0.26 ms | **met** (was 14× slower) |
| One typed char at end (`type_end`, CPU) | p95 4 ms | median 0.13 ms, p95 0.14 ms | median 5.14 ms, p95 5.37 ms | median 0.13 ms, p95 0.14 ms | **met** (was 39× slower) |
| One typed char on `new:` line (`type_new_line`, CPU) | p95 4 ms | median 0.16 ms, p95 0.21 ms | median 5.18 ms, p95 5.32 ms | median 0.17 ms, p95 0.18 ms | **met** (was 25× slower) |
| `new:` menu: answer to frame (`menu_open`, CPU) | recorded | median 0.29 ms, p95 0.33 ms | median 0.33 ms, p95 0.35 ms | median 0.33 ms, p95 0.35 ms | +0.02 ms |
| Key in open menu to frame (`menu_key`, CPU) | one frame | median 0.08 ms, p95 0.10 ms | median 0.11 ms, p95 0.13 ms | median 0.11 ms, p95 0.14 ms | met |
| Part menu: both answers to frame (`part_menu_open`, CPU) | recorded | median 0.49 ms, p95 0.50 ms | median 0.54 ms, p95 0.56 ms | median 0.54 ms, p95 0.55 ms | +0.05 ms |
| Segment key → server line → frame (`part_segment_to_line`, CPU) | one frame | median 0.43 ms, p95 0.45 ms | median 5.43 ms, p95 5.59 ms | median 0.55 ms, p95 0.59 ms | **met** (was 12× slower) |
| Tab to menu: stub server's two answers (`server_tab_to_answers`, wall) | 50 ms | median 0.15 ms, p95 0.44 ms (max 4.92 ms) | median 0.20 ms, p95 0.38 ms (max 5.84 ms) | median 0.17 ms, p95 0.46 ms (max 5.09 ms) | met |
| Stub server `set` answer (`server_set`, wall) | recorded | median 0.05 ms, p95 0.16 ms | median 0.06 ms, p95 0.20 ms | median 0.06 ms, p95 0.27 ms | unchanged |

**Typing budget regression (root cause proved, not tuned):** every path that mutates the long spanned `text_input` (`type_start`, `type_mid`, `type_end`, `type_new_line`, and `part_segment_to_line`) regressed from 0.14–0.45 ms p95 to 4.18–5.59 ms p95, missing the 4 ms typing budget across all four typing cases. Non-editing frames (`menu_open`, `menu_key`, `part_menu_open`) stayed within ~0.06 ms of baseline, and `markdown::spans` stayed at 7 µs.

- **Cause (proved via Rune's `frame-profile` + isolated `/tmp` build):** Rune commit `09569ff2aea78d15702346b267ac9a981f15d02d` (*"perf(rune-text): keep deferring plain ASCII paragraphs when other paragraphs have layout spans (#1900)"*, 2026-11-24). Running `rubric-app --features bench --script …` with `RUNE_FRAME_LOG` showed every keystroke reshaping **`shaped: 173`** paragraphs (`text_cpu: 4.64 ms`) instead of `1`. In `crates/rune-text/src/paragraphs.rs:912`, `09569ff2` changed `let can_defer = plain && ...` to `let can_defer = no_pills_or_blocks && ...`, while `reuse_keys` (line 902) stayed gated on `plain` (`layout_spans.is_empty()`). On any multi-paragraph (`> 64` lines) `text_input` with layout-affecting spans (headings, bold, italic), `plain` is `false`, so `reuse_keys` returns `None` and `edited` covers the whole document; `can_defer == true` then bundles plain ASCII lines into multi-line waiting-run keys (`"run"`) on every keystroke, which never match the individual shaped paragraphs in `prev.paragraphs`, breaking `before`/`after` prefix/suffix reuse and reshaping all 173 non-empty paragraphs on every key.
- **Resolution (fork pinned at `ac6b4825`, issue filed upstream):** reverting just that line (`can_defer = plain && ...`) on fork `lennox-davidlevy/rune` (`rubric-41cfc07-fix`, `ac6b4825f51e13f35628759255f644a8b411e9dc`) restored every metric to baseline (`type_start` 0.16 ms, `type_mid` 0.26 ms, `type_end` 0.14 ms, `type_new_line` 0.18 ms, `part_segment_to_line` 0.59 ms p95) while keeping `Tx::text_offset_at`, `Tx::text_line`, and `LineFill`. `scripts/check_rune_pins.py` reports `Rune pins agree`. Once `anomalyco/rune` fixes the issue, `app/Cargo.toml` returns to mainline `anomalyco/rune`.

#### Ready-to-file issue for `github.com/anomalyco/rune` (typing regression in `09569ff2`)

> **Title:** `rune-text`: commit `09569ff2` (#1900) breaks paragraph reuse in spanned multi-line `text_input`, reshaping every paragraph on each keystroke (~30× slower)
>
> **Environment**
> - Rune rev: `41cfc073ca5845f1d689a41535d796f37a8f7eba` (regressed in `09569ff2aea78d15702346b267ac9a981f15d02d`, #1900)
> - Reproducer: multi-line `text_input` with `> 64` lines (218 lines, ~20 KB Markdown post) and layout-affecting `Span`s (`size`, `weight`, `italic` on headings/bold/italic).
>
> **What happens**
> Every single keystroke reshapes all 173 non-empty paragraphs (`shaped: 173`, `text_cpu: ~4.6 ms` per keystroke in release headless `Runtime::frame`) instead of only the edited paragraph (`~0.15 ms` before `09569ff2`).
>
> **Why (`crates/rune-text/src/paragraphs.rs:895-937`)**
> 1. Because `layout_spans` is non-empty, `plain` is `false` (line 898), so `reuse_keys` (line 902) is skipped and `edited` spans the entire document (`count_newlines > LAZY_MIN` = 64).
> 2. Commit `09569ff2` changed `can_defer` (line 912) from `plain && ...` to `no_pills_or_blocks && ...`, so `runs` (`Runs { edit: true, ... }`) is `Some(...)` on every keystroke.
> 3. `key_paragraphs` groups plain ASCII lines between line `EAGER_START` (4) and `lines - EAGER_END` (24) into multi-line waiting-run records keyed with `"run"`, while `prev.paragraphs` holds the already-shaped individual paragraphs (one record per line).
> 4. Because the waiting-run keys never match `old`'s per-paragraph keys, `before` stops at the first run and `after` stops at the last run; every paragraph in between gets `kept = None` and reshapes from scratch on every keystroke.
>
> **Verification**
> Changing line 912 back to `let can_defer = plain && ...` on `41cfc07` drops p95 per-keystroke CPU on the same 218-line Markdown post from 4.18–5.37 ms back to 0.13–0.29 ms (and single-line replacement from 5.59 ms to 0.58 ms).
>
> **Suggested fix**
> Do not defer lines into waiting runs when `prev` is already shaped and `reuse_keys` did not run (or extend `reuse_keys` to handle spanned text / match individual lines against `prev` before bundling runs), so editing a spanned multi-line field preserves `before`/`after` paragraph reuse.

### Pictures compared

Debug headless snapshots (`rubric-app sites/app-slice/pages/posts/long.md [--scene themes] --snap <file> --at 1`, 2800×1800 at 2× scale) kept outside the repo in scratch storage:

- **Layout and geometry:** identical. Both `themes` (892 instances, 141 layout nodes, 876 glyphs) and writing-only (778 instances, 15 layout nodes, 770 glyphs) draw the exact same Literata serif writing, Instrument Sans title bar and theme list, line spacing, colors, caret position, and panel placement.
- **Panel corners and shadow:** identical to the eye; pixel comparison over the panel border/shadow band found 156 pixels differing by at most 1/255.
- **Text antialiasing (the only visible/measurable difference):** 0.174% of pixels in `themes` (8,778 of 5,040,000) and 0.175% in writing-only (8,841 of 5,040,000) changed, all on text glyph edges across the title bar, panel labels, and writing (0 changed pixels in the right pane). Changed pixels skew lighter (6,992 lighter vs 1,786 darker in `themes`; 7,432 lighter vs 1,409 darker in writing-only), matching Rune's Linux text rasterizer update (`FontSmoothing::WindfoilChromium` default and Linux text gamma curve). Visually indistinguishable at normal viewing distance.

### What Rune lacked, looked for again (Task 4)

1. **The text position under a right-click.**
   - **Yes.** `Tx::text_offset_at(key, x, y, f)` (`crates/rune/src/el/tx/pick.rs:43`, backed by `Runtime::text_offset_at` in `crates/rune/src/runtime/api.rs`) maps a window point (`PointerPress::x`/`y` from `El::on_secondary_press`, `crates/rune/src/el/handlers.rs:406`) to `Option<usize>` (UTF-8 byte offset) in any mounted, non-exiting, non-secure text or `text_input` (including `"editor"`), running `f(&mut S, Option<usize>, &mut Tx)` after the handler and before the view commit.
   - **Handler precedence is preserved.** In `crates/rune/src/runtime/input/secondary.rs:111-116`, `secondary_target` checks `n.handlers.on_secondary_press.is_some()` before `editable_field_menu(index)`, and `queue_field_menu` (`secondary.rs:464-469`) declines whenever `on_secondary_press` is set, dispatching `Action::SecondaryPress` (`secondary.rs:378-380`) ahead of Rune's built-in Cut/Copy/Paste menu.
   - **How the right-click menu would be built:**
     1. Attach `.on_secondary_press(|_, p, tx| tx.text_offset_at("editor", p.x, p.y, ...))` to the `"editor"` `text_input` in `app/src/lib.rs`.
     2. In the callback, on `Some(byte)`, place the caret at `byte` (unless `byte` lies inside an active selection), update `last_range` / cursor line, and open that line's menu through the same path Tab uses.
     3. Anchor the panel to the clicked line with `Tx::text_line("editor", byte, ...)` (or the moved caret), keeping Cut/Copy/Paste rows available on plain lines or selections.

2. **A line's rectangle other than the caret's.**
   - **Yes, both a line-box query and a built-in left bar/fill now exist.**
   - `Runtime::text_line(key, byte)` (`crates/rune/src/runtime/api.rs:580`, `crates/rune/src/runtime/selection/field_lines.rs:71`) and `Tx::text_line(key, byte, f)` (`crates/rune/src/el/tx/pick.rs:89`) return `Option<TextLine>` (`field_lines.rs:10`) for any byte in a `text_input` (focused or not): `TextLine { rect: [x, y, w, h], start, prev, next }` in window points after scrolling (`x`/`w` span the field's laid-out text, `y`/`h` are that visual line's). That gives both a panel's anchor on any line and the right-edge placement for a `new:` line's status label.
   - For the `new:` line's left edge itself, `LineFill::new(start, end).left_bar(width, color)` (`crates/rune/src/el/text_spec.rs:590`) attached via `El::line_fill` / `El::line_fills` (`crates/rune/src/el/text.rs:288`) draws display-only full-width backgrounds and left vertical bars over the visual lines intersecting `start..end` of a `text_input` without touching `TextEdit` or undo history (mapped across active IME preedits).

3. **Lines drawn in the field that are not in its text.**
   - **No.** Neither `InputSpec` (`crates/rune/src/el/input.rs`) nor `TextEdit` (`crates/rune-edit/src/lib.rs`) supports virtual/phantom lines or inlay text injected between lines of `edit.text`. `El::inline` (`crates/rune/src/el/pills.rs:207-210`) explicitly returns early as a no-op on any `text_input` (static text only); `El::placeholder` draws only when the entire field is empty; `Span`, `TextHighlight`, `LineFill`, `strike`, and `overline` only decorate existing bytes of `edit.text` without inserting vertical room or unbacked lines. Drawing a part's starter between its fences without mutating `TextEdit` is still not supported by `text_input`.

4. **A font family for a span.**
   - **No.** `Span` (`crates/rune-text/src/layout/span.rs:12-25`) still has only `start`, `end`, `weight`, `mono: bool`, `size`, `color`, `bg`, `bg_pad`, `underline`, and `italic` — no `family: Option<Family>` field. A span can switch to the mono slot (`.mono()`), not to another named or sans family inside a Literata field.

5. **The input method on a focus move.**
   - **Still resets the same way on both field-to-field focus moves and window focus gain.**
   - Every `FocusEffect::Moved` sets `self.ime_area = None` and `self.edit.ime_reset = true` (`crates/rune/src/runtime/input/focus.rs:557-561`).
   - `ime_sync_state` / `ime_sync_step` (`crates/rune/src/input/host_events.rs:657-661, 698-701`) passes `reset` to `ImeSync::step` (`host_events.rs:605-628`), which sets `set_allowed = Some(allowed)` whenever `reset || allowed != self.is_enabled()` (line 614).
   - `sync_ime` (`host_events.rs:723-746`) then runs `crate::platform::ime::cancel(window)` (a no-op on Linux/X11: `crates/rune/src/platform/ime.rs:187-188`) and executes:
     ```rust
     if let Some(allowed) = step.set_allowed {
         window.set_ime_allowed(false);
         if allowed { window.set_ime_allowed(true); }
     }
     ```
     So moving focus from one text input to another still calls `set_ime_allowed(false)` immediately followed by `set_ime_allowed(true)`.
   - On window focus loss (`crates/rune/src/window/host/events.rs:600-604`), `WindowEvent::Focused(false)` calls `l.window.set_ime_allowed(false)` and `self.ime.clear()`. On `WindowEvent::Focused(true)` (`events.rs:608-613`), it either sets `rt.edit.ime_reset = true` (when `rt.stale()`) or calls `sync_ime` immediately while `self.ime` is `Disabled`; in both paths `sync_ime` calls `set_ime_allowed(false)` and then `set_ime_allowed(true)` again. Window creation (`crates/rune/src/window/host/create.rs:180-182`) also calls `set_ime_allowed(false)` and sets `ime_reset = true`.
   - **Changelog check:** nothing in `CHANGELOG.md` or `changelog/unreleased/` mentions fcitx or the X11/XWayland lost-keyboard issue. Recent IME changes cover Wayland `zwp_text_input_v3` cursor-area deduplication (`2026-11-23-ime-cursor-area-dedup.md`), `App::on_ime` / `El::ime_cursor` and `Ime::Disabled` (`2026-11-23-app-ime-disabled-ends-composition.md`, `2026-11-23-empty-ime-commit-outside-composition.md`, `2026-11-23-empty-ime-preedit-caret-follow.md`), macOS `OptionAsAlt` and full-width punctuation (`2026-11-13-ime-option-as-alt.md`, `2026-11-23-macos-ime-fullwidth-punctuation.md`, `2026-11-25-option-as-alt-mode.md`), Wayland layer-shell IME (`2026-11-24-wayland-layer-shell-ime.md`), and XWayland overlay/global-shortcut items (`2026-11-23-xwayland-prewarm-hidden-input.md`, `2026-11-24-xwayland-global-shortcuts-portal.md`).

6. **Changelog entries that answer workarounds in the app (named only; nothing changed).**
   - **Focus taken by a press on a panel row** (`look::keys_home` restoring `"editor"` focus after clicks): directly answered by **`El::preserve_focus_on_press(true)`** (`crates/rune/src/el/focus.rs:266`, `changelog/unreleased/2026-11-23-preserve-focus-on-press-focusable.md`), which runs `on_press` while leaving the currently focused text field focused instead of blurring it. Also **`El::keyboard_focus_only()`** (`2026-11-25-focus-ring-radius-keyboard-focus-only.md`) keeps a focusable control out of pointer focus.
   - **Hover refreshed on every build under a still pointer** (`lib.rs` using `on_pointer_move_local` instead of `on_hover_change`): partially answered by **hover hold during layout motion and app glides** (`CHANGELOG.md`, "Hover waits while layout moves content under a still pointer" / "A glide the app asked for holds a still pointer's hover until it stops", plus `2026-11-23-hover-ancestor-resize.md`), **`El::hover_delays(enter, leave)`** (`CHANGELOG.md`), and **`El::focus_highlight`** (`crates/rune/src/el/focus.rs:281`). Note that once motion settles (or on an instant mount), hover still lands under a resting pointer, so `on_pointer_move_local` remains stricter for a panel opening under a stationary pointer.
   - **Colors changing on springs** (`look.rs` passing `tx.color_motion(Spring::NONE)`): colors still spring by default (`El::instant_changes()` leaves colors animating), so `Tx::color_motion(Spring::NONE)` is still needed, and **`Spring::NONE`** is now `Curve::Instant` (no longer stretched into a fade under Reduce Motion, `CHANGELOG.md`) with text colors landing on the same frame instead of hitting the 0.1 s floor (`2026-11-08-text-color-instant.md`).
   - **Other app workarounds now directly answered by Rune `41cfc07`:**
     - **Caret move polled in `App::on_frame_drawn`** (`main.rs:156`): answered by **`El::on_input_selection`** (`2026-11-25-pill-press-and-input-selection.md`), firing in the same turn before view rebuild whenever runtime input changes `(edit.anchor, edit.focus)`.
     - **Keeping panels inside the writing pane** (`panel::place` instead of `anchored_fit`): answered by **`El::anchored_in(boundary_key)`** and `anchor_rect_in(...)` (`2026-11-24-anchor-placement-and-boundary.md`), clamping and flipping overlays inside a named boundary element intersected with the window, plus `Cx::anchor_placement(key)`.
     - **Default white caret/placeholder/selection on `text_input`**: **`2026-11-24-text-input-caret-color.md`** inherits `El::color(c)` for uninked caret, placeholder (`alpha(0.4)`), and selection (`alpha(0.2)`).
     - **Ancestor key interception before a focused field**: **`El::on_key_preview`** (`2026-11-25-on-key-preview.md`).

### Keyboard follow-up: both texts ready for after David's row D3

#### A. If the keyboard is still lost with `RUBRIC_IME=1` — issue for `github.com/anomalyco/rune`

> **Title:** X11/XWayland + fcitx5: toggling `set_ime_allowed(false)` then `set_ime_allowed(true)` on every focus move drops all subsequent keyboard events
>
> **Environment**
> - Rune rev: `41cfc073ca5845f1d689a41535d796f37a8f7eba` (vendored `winit 0.30.13`)
> - OS / desktop: Omarchy (Arch Linux), Hyprland 0.56.2 on Wayland, XWayland 24.1.14, NVIDIA RTX 5090 (open driver 615.78.08)
> - Input method: fcitx5 via XIM (`XMODIFIERS` set for fcitx5)
> - Window runs on X11 through XWayland (`WAYLAND_DISPLAY` unset, `GDK_BACKEND=x11`)
>
> **Steps to reproduce**
> 1. Run a Rune app with two `text_input` elements on X11/XWayland with fcitx5 active (e.g., a main multi-line `text_input` and a second `text_input` in an overlay/panel).
> 2. Repeatedly move focus from the first `text_input` to the second (`Tx::focus`) and back to the first, typing a character in each (in our trace, moving focus into and out of the second field ~6–20 times).
> 3. Continue typing in the focused `text_input`.
>
> **What happens**
> After several focus transitions between text inputs (intermittently, ~1 in 6 in a traced run), the window stops receiving keyboard input completely (neither `KeyboardInput` nor `Ime::Commit` arrives). Pointer events continue to work normally, and Rune's focus state still reports the `text_input` as focused. Running the same app with `XMODIFIERS=@im=none` never reproduces the loss.
>
> **Where Rune does it**
> 1. `crates/rune/src/runtime/input/focus.rs:557-561`: every `FocusEffect::Moved` sets `self.ime_area = None` and `self.edit.ime_reset = true`.
> 2. `crates/rune/src/input/host_events.rs:614-616` (`ImeSync::step`): whenever `reset` is `true`, it sets `set_allowed = Some(allowed)` even when IME was already enabled and remains enabled (moving from one non-secure `text_input` to another).
> 3. `crates/rune/src/input/host_events.rs:727-730` (`sync_ime`): whenever `step.set_allowed` is `Some(allowed)`, it unconditionally calls `window.set_ime_allowed(false)` and then (if `allowed`) `window.set_ime_allowed(true)` back-to-back in the same frame.
> 4. `crates/rune/src/window/host/events.rs:603, 609-611`: `WindowEvent::Focused(false)` calls `set_ime_allowed(false)` and clears `self.ime`, and `WindowEvent::Focused(true)` triggers `sync_ime` again (which also calls `set_ime_allowed(false)` then `set_ime_allowed(true)`).
>
> On X11/XIM (`winit`), each `set_ime_allowed(false)` / `set_ime_allowed(true)` pair appears to trigger an XIM state transition under fcitx5; doing that repeatedly on focus transitions between two text inputs intermittently leaves the window receiving no keyboard events.
>
> **Suggested fix**
> - When focus moves from one enabled text input to another (and especially when no IME preedit composition was active), keep IME enabled instead of toggling `set_ime_allowed(false)` + `set_ime_allowed(true)`: only update the cursor area (`set_ime_cursor_area`) and cancel any active composition if one was in progress.
> - In `sync_ime` (`host_events.rs:727-730`), avoid calling `window.set_ime_allowed(false)` before `window.set_ime_allowed(true)` when IME is already disabled (`!was_enabled && allowed`, e.g., on `WindowEvent::Focused(true)` after `Focused(false)` already disabled it).

#### B. If the keyboard is NOT lost with `RUBRIC_IME=1` — exact lines to remove from `app/src/main.rs`

1. In the doc comment on `x11_session` (`app/src/main.rs:14-15`), remove `The X11 input method is off too (below).`
2. In `x11_session` (`app/src/main.rs:29-35`), remove:
   ```rust
           // No X11 input method: Rune turns the window's input method off and on at every focus
           // move between text inputs, and under fcitx5 through XWayland that now and then leaves
           // the app with no keys at all (the findings, slice 3, sitting 4). Composing (Chinese,
           // Japanese, Korean) is lost with it until Rune is fixed; RUBRIC_IME=1 keeps it.
           if std::env::var_os("RUBRIC_IME").is_none() {
               std::env::set_var("XMODIFIERS", "@im=none");
           }
   ```

### Native run of section D (David, 2026-11-26)

- **Window & page (`D1`):** opens natively on Omarchy/Hyprland through XWayland with the writing on the left, live page on the right (`page loaded … 126 ms`, post `180 ms`), and no second title bar or client-side window frame.
- **Typing & latency (`D2`, `D3`, `D11`):** on stock `41cfc07`, typing latency felt noticeably worse on screen (matching the `09569ff2` 5 ms/keystroke regression; fixed by the `ac6b4825` fork pin above). For `D11` (`Tab` on `::: quote`), 11 of 15 Tabs drew in 1.5–4.3 ms (server 0.9–3.2 ms), while 4 spiked to `34.3 ms` (`server 17.1 ms`) and `50.8–51.0 ms` (`server 33.6–33.7 ms`) — exact ~17 ms (60 Hz frame) multiples across the two sequential `rubric/part` → `rubric/draft` UI-thread round trips plus `on_frame_drawn`.
- **Right-click (`D9`):** right-clicking in the editor showed no menu at all on Linux — **not a regression**. Rune's built-in `field_menu` uses native OS popups (`NSMenu` on macOS, `TrackPopupMenuEx` on Windows); on Linux, `popup_menu_supported()` is `false` on both `0ca0756` and `41cfc07` (`crates/rune/src/popup_menu/mod.rs:47-67`), so `field_menu` shows nothing unless an app hooks the new opt-in `App::on_field_menu` fallback (#2025) or handles right-click itself via `El::on_secondary_press` (which Rubric will do in slice 4).
- **Idle CPU (`D10`):** under 1%.
- **Keyboard with `RUBRIC_IME=1` (`D12`–`D15`):** passed all 20 rounds in and out of `Cite` with zero lost keys. (Note: `ime_reset` still toggles `set_ime_allowed(false)`/`true` in `41cfc07`, so whether the intermittent loss is truly gone or only rarer should be watched if `XMODIFIERS=@im=none` is removed.)
- **Pre-existing slice-3 bug reproduced during D (`⇒ change quote` + Tab):** on `::: quote cite=a : <something>` with ghost pick `⇒ change quote`, Tab opened the panel at the top-left of the pane and sprang it horizontally to the middle-top. Diagnosed (not changed here): `part::answered` (`app/src/part.rs:240-248`) clears `s.anchor = None`, pushes both `part` and `change`, and sets `s.focus_field = true` (the only place in `app/` that sets it), so `state::follow_up` calls `tx.focus("panel-field", false)` in the same turn. Rune's `commit()` (`commit.rs:550-555`) moves focus to `"panel-field"` and discards Pass 1 before `panel-anchor`'s `on_layout` runs; Pass 2 then sees `s.anchor == None` and `cx.caret("editor") == None`, falling back to `[s.pane[0] + PAD, s.pane[1] + TOP]` (`x = 24, y = 96`), which Frame 1 locks into `s.anchor` and Frame 2 then springs rightward to `ed[0]` while keeping `y = 96`.
- **Still unseen:** macOS build and runtime.

## Slice 4: the right-click and a draft's line

Built 2026-11-26 on branch `slice-4` off `main`, from [app-slice-4.md](app-slice-4.md). No Jev calls, no real drafts, no window opened on David's display.

### What the slice found out

- **Panel placement on a right-click (Task 1).** Inside `Tx::text_offset_at`'s callback (`run_pick_reads`, before the frame's commit), moving the caret with `s.edit.set_caret(byte)` does not update `Cx::caret("editor")` until after that frame paints. A synchronous menu opened immediately (empty line or writing line) would therefore read the previous caret's line and lock it into `s.anchor`. Queuing `Tx::text_line("editor", s.edit.focus, ...)` and holding panel rendering behind `s.anchor_wait` for that one frame (which Rune advances automatically because `pending.pick_reads` keeps `needs_commit()` true) anchors the panel to the pressed line on its very first drawn frame.
- **Panel jump on `⇒ change quote` + Tab (Task 2).** Reproduced headless (`frame 0: panel x 26.5625 != line x 78.5`, matching the `x = 24` fallback plus the 0.98 insertion scale). Fixed by calling `Tx::text_line("editor", s.edit.focus, ...)` in `part::tab` (runs in the same frame before commit, while the editor still has focus) and preserving `s.anchor` across `close_panels` when `Anchor::holds` still matches the caret's line and editor width.
- **`rubric/draft` with no action on a line of words (Task 3).** Checked `src/server/main.ts:335` and `src/server/workspace.ts:701-740, 820-847, 983-990`: `workspace.look` returns `undefined` (`null`) immediately on a line of words (`#newLine` requires `d.kind === "new"`; `#draftLine` -> `#ownPart` requires `d.plain`), with zero disk writes, zero disk reads, and zero Jev calls. Sending `rubric/part` and `rubric/draft` together in `part::tab` is therefore free on words lines and cuts a part line's menu to one round trip.
- **Why an answer sometimes waited a frame or two (Task 3).** Checked Rune `ac6b482` (`window/surface.rs:177`, `window/host/events.rs:188,631`, `window/host/draw.rs:512`, `window/host/lifecycle.rs:548`). On Linux X11/XWayland, Rune configures `PresentMode::AutoVsync` (FIFO). Server answers arrive on `lsp-read` and post `WakeEvent::App`, which waits on the UI thread until any in-flight `RedrawRequested` finishes `surface.get_current_texture()` (blocked on vsync, ~16.7 ms at 60 Hz). Previously, `part::tab` made two sequential round trips across the UI thread, and `main.rs` used `AppHandle::update` (requesting a redraw unconditionally on every incoming message, including unhandled notifications such as `rubric/picks` and intermediate answers). Sending both requests together removes the second round trip, and switching `main.rs` to `AppHandle::update_if` with `state::incoming -> bool` skips redundant redraws for unhandled notifications, stale answers, and the first half of a paired `rubric/part` + `rubric/draft` response. (Tab's own handled `KeyboardInput` still calls `request_redraw()` inside Rune, so an answer arriving while that frame is mid-present can still wait for one vsync.)
- **Where Rune draws `LineFill::left_bar` against field padding (Task 4).** Checked `crates/rune/src/runtime/paint/content.rs:325-394` and `crates/rune/src/runtime/paint/helpers.rs:238-249`. `emit_line_fills` receives `(x0, x1)` where `x0 = zr[0] + ins[0]` (inside the element's left padding and border) — the exact same `x` where left-aligned text starts (`origin[0] = text_x(spec, x0, ...)`). `LineFill::left_bar` therefore always paints directly under the first character with no gap, regardless of field padding. The app draws the 2-point bar as its own element at `editor_rect[0] - 18.0` from `TextLine` instead, using the design's dotted (`Not started`, `ink3`), dashed (`Drafting`, `accent`), and solid (`Ready` in `accent`, `Failed` in `fail`) bars.
- **Whether the view can read `text_line` while it builds, and idle CPU (Task 4).** Checked `crates/rune/src/runtime/cx.rs` whole: `Cx` has `caret` only, no `text_line`; only `Tx::text_line` and `Runtime::text_line` exist. The app stores each draft line's box relative to `editor_rect[1]` (`state::DraftBox { dy, h, wrapped, text_w }`), re-querying `Tx::text_line` only when `(version, editor_w, editor_h, marks_sig)` changes (edits, diagnostics, resizes, or wrap-induced height changes). Plain scrolling moves `editor_rect[1]` via `El::on_layout_tx` without re-querying `text_line` or re-measuring text, lines outside the writing viewport draw nothing, long or wrapped lines hide the label, and a settled `Ready` line asks for no frames and schedules no timers (`a_new_line_has_its_edge_and_label_for_every_state_and_no_other_line_does`).

### Numbers

Release build (`cargo run --release --features bench --bin typing -- --server`, post `sites/app-slice/pages/posts/long.md`, 19,937 bytes, 3,933 words, 218 lines):

| Metric | Budget | Move (`ac6b4825`) | Slice 4 | Status |
|---|---|---|---|---|
| `cargo test` / `-- --ignored` | all pass | 160 passed / 3 passed | 174 passed (89 unit + 85 headless) / 3 passed | met |
| `markdown::spans` (100 runs, wall) | median 1 ms | median 0.0066 ms, p95 0.0069 ms | median 0.0069 ms, p95 0.0071 ms | met |
| One typed char at start (`type_start`, CPU) | p95 4 ms | median 0.15 ms, p95 0.16 ms | median 0.16 ms, p95 0.21 ms | met |
| One typed char in middle (`type_mid`, CPU) | p95 4 ms | median 0.25 ms, p95 0.26 ms | median 0.26 ms, p95 0.28 ms | met |
| One typed char at end (`type_end`, CPU) | p95 4 ms | median 0.13 ms, p95 0.14 ms | median 0.13 ms, p95 0.14 ms | met |
| One typed char on `new:` line (`type_new_line`, CPU, edge + label drawn) | p95 4 ms | median 0.17 ms, p95 0.18 ms | median 0.21 ms, p95 0.27 ms | met (~15× under) |
| `new:` menu: answer to frame (`menu_open`, CPU) | recorded | median 0.33 ms, p95 0.35 ms | median 0.34 ms, p95 0.36 ms | unchanged |
| Key in open menu to frame (`menu_key`, CPU) | one frame | median 0.11 ms, p95 0.14 ms | median 0.11 ms, p95 0.13 ms | met |
| Part menu: both answers to frame (`part_menu_open`, CPU) | recorded | median 0.54 ms, p95 0.55 ms | median 0.48 ms, p95 0.50 ms | faster |
| Segment key → server line → frame (`part_segment_to_line`, CPU) | one frame | median 0.55 ms, p95 0.59 ms | median 0.55 ms, p95 0.58 ms | met |
| Tab to menu: stub server's two answers (`server_tab_to_answers`, wall) | 50 ms | median 0.17 ms, p95 0.46 ms (max 5.09 ms) | median 0.13 ms, p95 0.45 ms (max 4.21 ms) | met (parallel) |
| Stub server `set` answer (`server_set`, wall) | recorded | median 0.06 ms, p95 0.27 ms | median 0.06 ms, p95 0.27 ms | unchanged |

### What no one saw

- Everything in a real window: right-click on each line kind (writing, empty, part, words, `new:`), right-click inside a selection followed by Copy, right-click with a pick showing, Tab on `⇒ change quote` opening in place with no jump, ten Tabs on a part's line printing real `menu drawn` timings in a live window, the dotted/dashed/solid draft edges and right-end labels through all four states, smooth scroll tracking and off-screen clipping, long-line label hiding, and idle CPU on screen. Those are section E of `testing/TESTING.md`.
- macOS build and runtime.

## The shell, part 1

### Sitting 1: the window and the toolbar

Built 2026-11-26 on branch `shell` off `slice-4`, from [app-shell.md](app-shell.md). No Jev calls, no real drafts, no window opened on David's display.

#### What the sitting found out

- **Borderless window and the web view (`app/scripts/run-nested.sh`).** Could not be run live here: `Xephyr`, `Xvfb`, `i3`, `xdotool`, and `xdpyinfo` are not installed on this Omarchy (Hyprland/Wayland) machine, `DISPLAY` is unset, and no window may be opened on David's display. Source inspection of Rune `ac6b482` (`crates/rune/src/window/spec.rs:288`, `crates/rune/src/window/host/create.rs:55-98`) confirms `WindowOptions { borderless: true, ..Default::default() }` passes `.with_decorations(false)` to winit, which on X11 only sets `_MOTIF_WM_HINTS` without changing the X11 window ID (`RawWindowHandle::Xlib`/`Xcb`), client coordinate origin `(0, 0)`, or child-window attachment used by `wry::WebViewBuilder::build_as_child`. Borderless is built on Linux and left for David's native check in section F of `testing/TESTING.md`.
- **Whether Rune draws SVG paths for the toolbar icons.** **Yes.** Rune `ac6b482` (`crates/rune-text/src/icon.rs:22-386`, `crates/rune/src/el.rs:443`) renders monochrome SVG icons via `rune::Icon { name, view, body }` and `rune::icon(&Icon, size).color(...)`, supporting `<rect rx="..."/>` and `<path d="..."/>` with `fill="none"`, `stroke="currentColor"`, and `stroke-width`. The toolbar draws the design's exact SVG icons (drawer, view, chevron, open in browser, close).
- **Where the app reads the post's path for Open in browser.** Checked `src/server/main.ts:162-164, 227, 254-262, 412, 449` and `src/server/workspace.ts:374-378, 2111-2121`: `rubric/serving` carries only the site's root URL (`http://127.0.0.1:<port>/`), and `rubric/cursor` pushes `{ source, url, line }` only to the SSE relay (`opts.cursor`), never back to the LSP client. Reading the URL from WebKit's `loaded` callback would not cover writing-only mode, `RUBRIC_NO_PAGE=1`, macOS, or headless tests. The server now sends a small notification `rubric/page` (`{ uri, url }`) to the connection when `rubric/cursor` resolves a page, and the app joins it with `rubric/serving` for Open in browser.
- **Keys while the pointer rests over the page: (a) X11 event masks vs (b) GTK `key-press-event` to `Tx::send_key`.** Checked `wry-0.57.2/src/webkitgtk/mod.rs:144-247`, `wry-0.57.2/src/webkitgtk/synthetic_mouse_events.rs:10-46`, GTK 3.24 (`gdk/x11/gdkwindow-x11.c`, `gtk/gtkwindow.c`, `WebKitWebViewBase`), and Rune `ac6b482` (`crates/rune/src/el/tx.rs:577`, `crates/rune/src/runtime/frame/latch.rs:101`, `crates/rune/src/el/handlers.rs:470`). **Chose (b).** In (a), `wry`'s `build_as_child` wraps its X11 container window (`XCreateSimpleWindow`) in a foreign `GdkWindow` owned by a toplevel `gtk::Window` and exposes only `WebViewExtUnix::webview()`; GTK3 manages both core `XSelectInput` and XInput2 (`XI_KeyPress` / `XI_KeyRelease` via `GdkX11DeviceXI2`) from cached `GdkEventMask`s across the foreign window and child `GdkWindow`s, both `gtk_window_realize` and `WebKitWebViewBase` select key events, and raw Xlib `XSelectInput` conflicts with GDK's cached masks and misses any internal WebKit subwindow or mask refresh. In (b), X11 delivers keys over the page directly to `x11_window` (`webview.toplevel()`), so connecting `key-press-event` (and `key-release-event` to stop stray releases) on `webview.toplevel()` and `webview` catches every key even before `webview` has been clicked or focused. While the page does not hold keys (at start, and after any press in the app via Rune's `El::on_any_press`), the handler returns `glib::Propagation::Stop`, translates any `gdk::EventKey` (named keys, function keys, numpad, `ISO_Left_Tab`, printable Unicode via `gdk_keyval_to_unicode`, and `Ctrl` command chords — every key, typing included) to `rune::KeyEvent`, and forwards it through `AppHandle::update(|_, tx| tx.send_key(ev))` into Rune's normal `Runtime::key` path; `webview`'s `button-press-event` hands keys to the page (`Propagation::Proceed` so WebKit keeps selection and `Ctrl+C`) until the next press in the app sends `PageCmd::Keys(false)`. No new crate or X11 FFI is needed (`gtk::gdk` is re-exported by `gtk 0.18.2`), and the key translation and state transitions are unit- and headless-tested.

#### What no one saw

- **Seen on Xvfb (added in sitting 2's review cleanup; `app/scripts/run-nested.sh` now runs on Xvfb with Arch's `/usr/share/vulkan/icd.d/lvp_icd.json`):** borderless window on Linux with the wry WebKitGTK web view attached and rendering the post (`page loaded …/posts/long/ 148 ms`), the SVG toolbar icons and centered title/saved state, `Ctrl+3` page-only view with the View popover open over the 300-point pane-colored yielded column and its right-edge hairline (matching picture 93), `Esc` and `Ctrl+1` restoring both panes, and `Ctrl+W` closing the window cleanly with no lingering processes.
- **Still unseen:** dragging the top row to move a floating window under Hyprland, resizing from all 8 window edges and corners under Hyprland, toolbar hover tooltips on screen, resizing through 760 points wide live, `xdg-open` launching the system browser on `Ctrl+Shift+B` / Open in browser, clicking the circular close button in a native window, live X11/WebKitGTK key forwarding with the pointer over the page (including clicking in the page to copy with `Ctrl+C` and clicking back in the writing to paste with `Ctrl+V`), native NVIDIA/XWayland rendering, and macOS build/runtime. Those are section F of `testing/TESTING.md`.

### Sitting 2: saving, and the site's pages

Built 2026-11-27 on branch `shell`, from [app-shell.md](app-shell.md), together with sitting 1's five review cleanups. No Jev calls, no real drafts, no window opened on David's display.

#### What the sitting found out

- **What wakes the app for autosave with zero idle CPU.** Rune's `Tx::wake_after` + `AppSpec::poll` (`state::poll`, sharing the poll hook with `insert::poll`) schedules a single deadline via winit's `ControlFlow::WaitUntil` with no extra timer thread. Every edit marks `s.save_arm`, `state::schedule_save` arms `s.save_due = Some(clock + 1.0)` and calls `tx.wake_after(1s)`, a second edit before the second moves `save_due` forward (an earlier wake simply reschedules the remainder without drawing), and once written `save_due` clears so nothing wakes while idle. Measured on Xvfb via `app/scripts/run-nested.sh` (release build, 6 s quiet window after autosave): **0.00% CPU**.
- **Cold-start page race on a fresh site.** During Xvfb verification on a fresh temporary site, `src/server/site-process.ts` announced `rubric/serving` (`http://127.0.0.1:<port>/`) right after spawning `hugo server`, ~100–200 ms before Hugo finished its first build and bound port 1415; WebKit hit `Connection refused` at 107 ms and stayed on its connection error page because `rubric-live.js` never loaded. Pre-starting the site's stub server and waiting for HTTP 200 (as `app/scripts/measure-window.sh` does) lets the post load cleanly in ~148 ms. (`site-process.ts` was not modified, as it is outside sitting 2's file scope.)
- **Bare Xvfb focus.** Without a window manager on Xvfb, X11 does not focus Rune's window automatically; `xdotool windowfocus --sync` hands keyboard input to the window for automated Xvfb checks.

#### What was seen on Xvfb, and what no one saw

- **Seen on Xvfb** (release binary against a temp copy of `sites/app-slice` with the live Hugo post drawn, every screenshot inspected): typing changes the top row to `Edited` and leaves the file unwritten at 0.2 s; after ~1.3 s the file is written, the page updates live, and the top row reads `Saved`; idle CPU over 6 s on a clean post is `0.00%`; making `pages/posts` read-only (`chmod 555`) and typing gives `Not saved` (red, weight 600) in the top row and `Post not saved` / `The site folder could not be written.` / `Retry Ctrl+S` under the writing (picture 99) and as a full-width 34-point foot strip in page-only view (picture 102); making the folder writable (`chmod 755`) and clicking `Retry` writes the file and clears both; typing and closing immediately with `Ctrl+W` saves the unsaved text before exit; starting on the site folder opens the newest post (`Harbour light at dusk`, `2026-11-26`) with its live page drawn.
- **Still unseen:** native Hyprland/XWayland run (section G of `testing/TESTING.md`), and macOS build and runtime.

### Sitting 3: the drawer

Built 2026-11-27 on branch `shell`, from [app-shell.md](app-shell.md). No Jev calls, no real drafts, no window opened on David's display.

#### What the sitting found out

- **Cheapest sound disk-change comparison before every write.** A single `std::fs::metadata` (`stat(2)`) call returns file length (`len`), modified time (`modified`, nanosecond resolution), and on Unix inode (`ino`) and status-change time (`ctime`) in one syscall (`0.28 µs` median, `0.29 µs` p95 on tmpfs, vs `1.32 µs` tmpfs / `8.60 µs` ext4 for `read_to_string` on the 20 KB post — zero file reads on the untouched path). Comparing `DiskStamp { len, modified, ino, ctime }` against what the app recorded on open/reload/save skips reading the file on the common untouched path; whenever any metadata field differs (size change, mtime/ctime change, or atomic-rename replacement with a new inode even in the same coarse timestamp tick), the app reads the file and compares its bytes against `s.saved`, refusing to overwrite only when the text actually differs (so `touch` or a no-op write does not trigger a false conflict). The one theoretical gap is an in-place overwrite of identical byte length within the same ~1–4 ms kernel coarse-clock tick without rename, which cannot occur across real external edits after autosave's 1 s window; adding `ino` and `ctime` closes the atomic-rename same-tick case at zero extra syscall cost.
- **500 posts in the drawer without `virtual_rows`.** Measured in release (`typing` benchmark, 500 posts + home page): opening the drawer takes `3.86 ms` median (`4.06 ms` p95) and pressing Up/Down takes `1.48 ms` median (`1.57 ms` p95) — more than 10× under a 16.7 ms frame — so `virtual_rows` is not needed.
- **How `"page"` reports its place during a slide, and larger-size sliding with zero ground bars.** Checked Rune `ac6b482` (`crates/rune/src/el/layout_watch.rs:73,153` and `crates/rune/src/runtime/elements.rs:558`): both `El::on_layout` and `El::on_drawn_layout` report where a spring comes to rest, never intermediate frames; `Runtime::presented("page")` inside `App::on_frame_drawn` reads the live drawn `[x, y, w, h]` directly from `self.paint.drawn` every frame with zero view rebuilds. Checked `wry-0.57.2/src/webkitgtk/mod.rs:976-990`: `WebView::set_bounds` always calls `gtk_window.move_`, `gdk_window.resize`, and `gtk_window.size_allocate` even when `(w, h)` is unchanged; `PageCmd::Move { x, y }` calls `gtk::Window::move_` + `gdk::Display::flush` with zero WebKit relayout. Positioning `"page"` with `.absolute(page_x, 0.0)` and `frame_motion` (Rune's layout spring for view switches, `Curve::tween(0.14, EASE_OUT / EASE_IN)` for drawer/View popover in page-only view) decouples its slide from the under-layer so writing/drawer/cover stay in place while the web view slides on top at `max(old_size, new_size)` (resized once before sliding when growing, once at rest when shrinking).

#### Numbers

Release build (`cargo run --release --features bench --bin typing -- --server`, post `sites/app-slice/pages/posts/long.md`, 19,937 bytes, 3,933 words, 218 lines):

| Metric | Budget | Slice 4 | Shell Part 1 (Sitting 3) | Status |
|---|---|---|---|---|
| `cargo test` / `-- --ignored` / `bun test` | all pass | 174 / 3 | 202 (98 unit + 104 headless) / 5 / 331 | met |
| `markdown::spans` (100 runs, wall) | median 1 ms | median 0.0069 ms, p95 0.0071 ms | median 0.0068 ms, p95 0.0070 ms | met |
| One typed char at start (`type_start`, CPU) | p95 4 ms | median 0.16 ms, p95 0.21 ms | median 0.18 ms, p95 0.20 ms | met |
| One typed char in middle (`type_mid`, CPU) | p95 4 ms | median 0.26 ms, p95 0.28 ms | median 0.29 ms, p95 0.30 ms | met |
| One typed char at end (`type_end`, CPU) | p95 4 ms | median 0.13 ms, p95 0.14 ms | median 0.16 ms, p95 0.17 ms | met |
| One typed char on `new:` line (`type_new_line`, CPU) | p95 4 ms | median 0.21 ms, p95 0.27 ms | median 0.24 ms, p95 0.31 ms | met |
| Tab to menu: stub server's two answers (`server_tab_to_answers`, wall) | 50 ms | median 0.13 ms, p95 0.45 ms | median 0.12 ms, p95 0.31 ms | met |
| Drawer open with 500 posts (`drawer_500_open`, CPU) | recorded | — | median 3.93 ms, p95 4.40 ms | no `virtual_rows` needed |
| Drawer Up/Down with 500 posts (`drawer_500_key`, CPU) | one frame | — | median 1.51 ms, p95 2.13 ms | met |
| Return on row to new 20 KB post drawn (`drawer_switch`, headless) | 50 ms | — | median 0.30 ms CPU / 0.33 ms wall, p95 0.35 ms | met |
| Return on row to new post drawn (live Xvfb, lavapipe software Vulkan) | 50 ms | — | `1.9–2.8 ms` short post, `11.0 ms` 20 KB post | met |
| View-switch & page-only drawer slide frame on 20 KB post (`view_switch_frame`, CPU) | max 16 ms | — | median 0.021 ms, p95 0.106 ms, max 0.625 ms | met (~25× under) |
| WebKit layouts per switch (Xvfb Ink `resize` + `ResizeObserver` probe, all 8 motions) | ≤1 / switch | — | 0 (`Ctrl+1→2`, `2→1`, `3→2`, `2→3`), 1 (`Ctrl+1→3`, `3→1`, `Ctrl+O` open/close) | met |

#### What was seen on Xvfb, and what no one saw

- **Seen on Xvfb** (release binary in Paper against a temp copy of `sites/app-slice` with four posts — including a draft and a 2025 post — plus Home and About, pre-started stub server serving live Hugo posts on port 1415, every one of 13 drawer screenshots and 12 mid/end view-switch frames inspected):
  - **Drawer & disk protection:** the drawer button renders at full ink and fills while open; `Ctrl+O` opens and closes the 300-point drawer over the writing without moving the writing behind it; rows render in server order (`Low Tide`, `Pages`: `Home`, `About`; `Posts`: newest first with `26 November`, `2 June`, `19 May · Draft`, `4 November 2025`), with the 2-point accent edge and weight 600 on the open post and the 1.5-point accent focus ring tracking `Down`/`Up`; typing while the drawer is open does nothing and `Esc` returns keys to the writing; an unsaved edit (`UNSAVED `) is written to disk before switching on `Return`, the new post draws in `1.9–2.8 ms` (short post) and `11.0 ms` (20 KB post), and WebKit navigates automatically to `/posts/ferry/` and `/posts/long/`; in `Ctrl+3` page-only view the page yields a 300-point column for the drawer in one step (no slide frames) and returns cleanly to the left edge after the drawer slides out with no blanking or misplacement; modifying the open post from another process prevents autosave from overwriting it, shows `Not saved` in red and `Post changed on disk` / `Another program changed this file.` / `Reload` in the status line, and clicking `Reload` replaces the writing and updates the live page; `Ctrl+W` exits cleanly with no lingering processes.
  - **View-switch & page-only drawer motion (20 KB `long.md` in Ink dark theme):** captured 66 fps (~15.15 ms/frame, 43 frames each = 344 frames total) across all 8 motions (`Ctrl+1→Ctrl+3`, `Ctrl+3→Ctrl+1`, `Ctrl+1→Ctrl+2`, `Ctrl+2→Ctrl+1`, `Ctrl+3→Ctrl+2`, `Ctrl+2→Ctrl+3`, and `Ctrl+O` open/close in page-only view) with an in-page `resize`/`ResizeObserver` IPC probe. Every frame was checked programmatically for Ink ground-color (`#141413`) columns, right-edge gaps, and blank pages, plus key mid-motion and settled frames were visually inspected: **0 ground-color bars**, **0 blank pages**, and the page was never drawn at any width other than its old or new width (`0` WebKit layouts on `Ctrl+1→2`, `2→1`, `3→2`, `2→3`; `1` layout on `Ctrl+1→3`, `3→1`, `Ctrl+O` open, and `Ctrl+O` close). On the single frame ~15 ms into `Ctrl+1→Ctrl+3` (`f_004.png`), an 8-px X11/WebKit resize seam appeared briefly near `x = 1333` before WebKit finished painting its newly grown 1394-px surface (gone by `f_005.png`, 15 ms later).
- **Still unseen:** native Hyprland/XWayland run (section H of `testing/TESTING.md`), hovering drawer rows and clicking inside the native page to dismiss on Hyprland, and macOS build and runtime.

## Back to Rune's own repository (2026-11-27)

Rune merged the fix for the typing slowdown into `dev` as `9396dcb` (their pull request #2512). A trial on branch `rune-trial-2`, which is `main` with only the pins in `app/Cargo.toml` changed, found:

- Nothing in `app/src/` or `app/tests/` had to change; `cargo test` (206) and the five tests against the real stub server pass as on the fork.
- Typing, `cargo run --release --features bench --bin typing -- --server`, on the 20 KB post: p95 0.15 to 0.28 ms a letter (the fork: 0.17 to 0.36 ms; `41cfc07` unfixed: 4.1 to 5.4 ms). Switching posts and a frame of a view switch cost what they did.
- On Xvfb with Hugo listening first, the builder ran sections F, G and H and found no row that differs, and captured 360 frames through the eight motions between views in Ink: no column of the ground, no blank page, no page at a width other than its old or new one. One frame of an 8-pixel seam at the right edge going from both panes to page only is there as before.
- David ran it natively on Hyprland and found nothing changed.

Not checked: the Mac, Windows, and composing input (fcitx5) on the new commit.

## The shell, part 2

### Sitting 4: a post's details

Built 2026-11-27 on branch `shell-2` off `main`, from [app-shell.md](app-shell.md). No Jev calls, no real drafts, no window opened on David's display.

#### What the sitting found out

- **A Rune `text_input` as the title line, scrolling with the writing and trading the caret with it.** **Yes.** Checked Rune `9396dcb` (`crates/rune/src/el/input.rs:78-132, 258-263, 315-320, 400-405`, `crates/rune/src/el/text.rs:726-739, 842-858`, `crates/rune/src/runtime/input/keys.rs:34-107`, `crates/rune-edit/src/input.rs:133-135, 271`).
  - **Styling & wrapping:** `text_input(&s.title_edit, fonts::title())` accepts `TextStyle { family: Family::Named("Literata"), ..TextStyle::new(30.0, 600.0).lh(37.5) }` (30 pt weight 600 Literata, line-height 1.25), `.color(p.ink)`, `.caret(p.accent, p.accent.alpha(0.25))`, and `.placeholder("Title", p.ink3)` (inheriting the field's 30 pt weight 600 Literata). Leaving `.single_line()` off lets long titles wrap cleanly inside the 540-point writing column (`t.wrap = true`), while line breaks are prevented by intercepting `Key::Enter` (including `Shift+Enter`/`Option+Enter`) in `on_input_key`, flattening `\r`/`\n` to spaces in `on_input_paste`, and stripping any stray `\r`/`\n` in `on_input_change` (e.g. IME commits).
  - **Scrolling together:** placing the title `text_input`, the quiet details line, and `"editor"` as siblings inside the single `.max_w(COLUMN).px(PAD)` column under the `"writing"` `ScrollSpec` viewport scrolls all three together as one document. Because `s.editor_rect` tracks `"editor"`'s own layout rect, panel anchors (`Anchor.dy`) and draft line boxes (`DraftBox.dy`) remain relative to `"editor"`'s top and adjust automatically when a long title wraps or when the quiet line changes height.
  - **Caret & focus handoff:** `on_input_key` runs before Rune's focus traversal and `TextEdit::key_in` (`keys.rs:34`). In `"post-title"`, `Enter` (no command/ctrl/alt) or `Down` at the end of the title (`range() == (len, len)`) sets `s.edit.set_caret(0)` and calls `tx.focus("editor", false)`. In `"editor"`, `Up` or `Backspace` at `(0, 0)` (no modifiers) when the title field is mounted sets `s.title_edit.set_caret(end)` and calls `tx.focus("post-title", false)`. Both fields enable `.reveal_caret_on_focus(true)` so jumping up from the writing scrolls the viewport to reveal the title when scrolled. (Note: on Linux `main.rs` keeps `XMODIFIERS=@im=none` by default, so moving focus between two `text_input`s does not trigger fcitx5's XIM loss; under `RUBRIC_IME=1`, Rune still resets IME on focus moves.)
- **Hugo behavior observed live on Xvfb while editing front matter.**
  - **Drafts (`draft: true`):** Hugo serves `Not here` (HTTP 404) for a post with `draft: true` because `site-process.ts` runs `hugo server` without `--buildDrafts` (answering the earlier "Not known" from part 1); unticking `Draft` in the Post panel removes the `draft:` line and brings the live page right back.
  - **Unparseable dates:** typing a free-form string such as `early summer` into `Date` keeps it as written in front matter and the quiet line (per Decisions), and Hugo's own error page reports `the "date" front matter field is not a parsable date` until a valid date (e.g. `15 July 2026` → `2026-07-15`) is entered.

#### Numbers

Release build (`cargo run --release --features bench --bin typing -- --server`, post `sites/app-slice/pages/posts/long.md`, 19,937 bytes, 3,933 words, 218 lines):

| Metric | Budget | Rune `9396dcb` (before part 2) | Sitting 4 (title + line shift) | Status |
|---|---|---|---|---|
| `cargo test` / `-- --ignored` / `bun test` | all pass | 206 / 5 / 331 | 218 (105 unit + 113 headless) / 6 / 331 | met |
| `post::split` + `post::join` (20 KB post, 200 runs, wall) | recorded | — | median 0.0007 ms, p95 0.0007 ms (0.7 µs) | met |
| `markdown::spans` (100 runs, wall) | median 1 ms | median 0.0068 ms, p95 0.0070 ms | median 0.0068 ms, p95 0.0082 ms | met |
| One typed char at start (`type_start`, CPU) | p95 0.4 ms | p95 0.15–0.28 ms | median 0.178 ms, p95 0.258 ms | met |
| One typed char in middle (`type_mid`, CPU) | p95 0.4 ms | p95 0.15–0.28 ms | median 0.279 ms, p95 0.296 ms | met |
| One typed char at end (`type_end`, CPU) | p95 0.4 ms | p95 0.15–0.28 ms | median 0.151 ms, p95 0.165 ms | met |
| One typed char on `new:` line (`type_new_line`, CPU) | p95 0.4 ms | p95 0.15–0.28 ms | median 0.245 ms, p95 0.353 ms | met |
| Return on row to new 20 KB post drawn (`drawer_switch`, wall) | 50 ms | median 0.33 ms, p95 0.35 ms | median 0.278 ms, p95 0.380 ms | met |
| Tab to menu: stub server's two answers (`server_tab_to_answers`, wall) | 50 ms | median 0.12 ms, p95 0.31 ms | median 0.155 ms, p95 0.306 ms | met |

#### What was seen on Xvfb, and what no one saw

- **Seen on Xvfb** (release binary against a temp copy of `sites/app-slice` with Hugo listening first on port 1415, every screenshot visually inspected):
  - **Title line, quiet line, and live editing (`coast.md` in Paper):** opens with 30-point Literata weight 600 title (`Three days on the coast path`), 12.5-point Instrument Sans quiet line (`12 June · coast, walking · estuary.jpg`) flush left 6 points below, 22 points before the body, and zero raw YAML in the writing; `Up` at the writing's start moves the caret to the end of the title; typing ` in June` updates the top row and the live Hugo page (`...on the coast path in June`) and autosaves while preserving `# keep this comment`, `hide: [comments, pager]`, and `cover: /images/estuary.jpg` byte-for-byte; `Return` moves the caret back to the writing's start without adding a line break.
  - **Post panel (`Ctrl+Shift+I`):** opens hung under the quiet line (quiet line shaded with `hover`) with `Post Ctrl+Shift+I`, `Title`, `Date` (`12 June 2026`), `Draft`, and `Tags` (`coast, walking`); typing `early summer` keeps it as written in front matter and the quiet line; typing `15 July 2026` writes `date: 2026-07-15`, shows `15 July` in the quiet line, and updates the live Hugo page (`July 15, 2026`); ticking `Draft` adds `draft: true` and `Draft` in the quiet line, unticking removes the `draft:` line completely; editing `Tags` to `coast, cliffs` writes `tags: [coast, cliffs]` and updates `#Coast #Cliffs` on the live page; `Esc` closes the panel and returns keys to the writing.
  - **Line shift on a post with 7 lines of front matter:** moving to `::: a quote` shows the dimmed `-> quote` pick on the exact body line, and `Tab` turns it into `::: quote` with the live Hugo page drawing the quote block.
  - **Scrolling (`long.md`):** scrolling down scrolls the title and quiet line away together with the writing.
  - **Unreadable front matter (`unreadable.md` with multi-line block `tags:`):** opens raw in the writing field with no title field and no quiet line, and Hugo still draws the page.
  - **No front matter (`nofm.md`):** opens with `Title` placeholder in `ink3`, `Untitled` in the top row, and `Post details` in `ink3`; `Up` and typing `Brand new` creates `---` front matter and saves cleanly.
  - **Ink dark theme + ~15 ms motion check:** opened `coast.md` in Ink with live Hugo page on the right, captured 40 frames at 66 fps (~15.15 ms/frame) across `Ctrl+Shift+I` opening the Post panel; verified programmatically (`0` blank page frames) and inspected frames visually (`f_005`, `f_010`, `f_015`, `f_025`, `09_ink_post_panel.png`): smooth fade/scale entrance, dark colors readable, zero ground bars or blank pages.
- **Still unseen:** native Hyprland/XWayland run (section I of `testing/TESTING.md`), clicking the quiet line with a real pointer on Hyprland, pasting multi-line text into the title field natively, and macOS build/runtime.

### Sitting 5: making and changing posts

Built on `shell-2` off `9b72117`.

#### Found out first

1. **What the server and Hugo do when a page file appears, is renamed, or is deleted while running.** Tested live against `runSite` + Hugo v0.169.0 (`--renderToMemory`) on a temp copy of `sites/app-slice` with an LSP connection over the site socket (`scratch/probe_s5.ts`):
   - **Appearing (`pages/posts/appeared.md`):** `site-process.ts`'s recursive `fs.watch` fires `workspace.fromDisk` after 50 ms, writes `content/posts/appeared.md`, Hugo rebuilds in ~4 ms and lists the post on `/` and serves `/posts/appeared/` with HTTP 200, and `rubric/pages` lists it immediately.
   - **Draft posts in live preview (`src/server/site-process.ts`):** `hugo server` previously ran without `--buildDrafts`, so every new post, duplicate, or `draft: true` post returned HTTP 404 (`Not here`) in the preview (caught by David during Section J on `morning-on-the-headland.md`). Fixed by passing `--buildDrafts` to `hugo server` in `src/server/site-process.ts` (`rubric build` in `src/build.ts` remains without `--buildDrafts`, so drafts still stay out of `public/`). Verified live: both `untitled.md` (`title: ""`, `draft: true`) and named draft posts now render HTTP 200 in the preview.
   - **Renaming / deleting a closed post:** `fromDisk` removes `content/posts/<old>.md`, `rubric/pages` drops the old entry (and lists the new one on rename), and Hugo rebuilds in ~3 ms and removes the deleted post from the home page `/` and post lists. Direct HTTP requests to the old `/posts/<old>/` URL still return HTTP 200 from Hugo's `--renderToMemory` store (even with `--disableFastRender`), because Hugo does not evict previously rendered in-memory output files on delete; navigating away via `rubric/cursor` (as Delete and Rename do) moves the web view to the next post.
   - **Server gaps found and fixed (`src/server/workspace.ts`, `src/server/pages.ts`):**
     1. When an **open** post is deleted or renamed on disk and then closed (`textDocument/didClose`), `fromDisk` skips the file while `#docs.has(file)` is true, and `workspace.close(file)` caught `ENOENT` from `readFile` silently without removing `content/<rel>`, leaving the deleted/old page drawn in `content/` and listed on Hugo's home page. Fixed: `workspace.close` now removes `content/<rel>` and clears `#written` when the closed file is no longer on disk, and `fromDisk` also clears `#written` on delete so creating another file with the same name (such as `untitled.md` again) is never skipped as a duplicate write.
     2. For a new post with explicit empty front-matter `title: ""`, `rubric/pages` (`parsePageMeta` in `src/server/pages.ts`) fell back to the filename (`"untitled.md"`). Fixed: an explicit empty `title: ""` in parsed YAML front matter now returns `"Untitled"` (with `fromContent: false` so `_index.md` still falls back to the folder name for `site`), matching the top row and the design.

#### Numbers

Release build (`cargo run --release --features bench --bin typing -- --server`, post `sites/app-slice/pages/posts/long.md`, 19,937 bytes, 3,933 words, 218 lines):

| Metric | Budget | Sitting 4 | Sitting 5 | Status |
|---|---|---|---|---|
| `cargo test` / `-- --ignored` / `bun test` | all pass | 218 / 6 / 331 | 231 (112 unit + 119 headless) / 7 / 333 | met |
| `post::split` + `post::join` (20 KB post, wall) | recorded | median 0.0007 ms, p95 0.0007 ms | median 0.0007 ms, p95 0.0007 ms | met |
| `markdown::spans` (100 runs, wall) | median 1 ms | median 0.0068 ms, p95 0.0082 ms | median 0.0071 ms, p95 0.0072 ms | met |
| One typed char at start (`type_start`, CPU) | p95 0.4 ms | median 0.178 ms, p95 0.258 ms | median 0.172 ms, p95 0.246 ms | met |
| One typed char in middle (`type_mid`, CPU) | p95 0.4 ms | median 0.279 ms, p95 0.296 ms | median 0.272 ms, p95 0.286 ms | met |
| One typed char at end (`type_end`, CPU) | p95 0.4 ms | median 0.151 ms, p95 0.165 ms | median 0.151 ms, p95 0.162 ms | met |
| One typed char on `new:` line (`type_new_line`, CPU) | p95 0.4 ms | median 0.245 ms, p95 0.353 ms | median 0.237 ms, p95 0.288 ms | met |
| Return on row to new 20 KB post drawn (`drawer_switch`, wall) | 50 ms | median 0.278 ms, p95 0.380 ms | median 0.292 ms, p95 0.318 ms | met |
| Tab to menu: stub server's two answers (`server_tab_to_answers`, wall) | 50 ms | median 0.155 ms, p95 0.306 ms | median 0.128 ms, p95 0.271 ms | met |

#### What was seen on Xvfb, and what no one saw

- **Seen on Xvfb** (release binary against a temp copy of `sites/app-slice` with Hugo listening first on port 1415, every screenshot visually inspected):
  - **Unsaved writing kept (`01_unsaved_kept.png`, `02_after_unsaved_open.png`):** opening `coast.md` with `.rubric/unsaved/posts/coast.md` present shows `Unsaved writing kept` (`Writing from an earlier close was saved aside.`) with `Open` and `Discard` at the bottom of the writing pane; clicking `Open` replaces the writing and live Hugo page with `"Rescued writing from an earlier close."`, autosaves to `coast.md`, and removes the rescued file from `.rubric/unsaved/`.
  - **Drawer `+ New post` and hover `···` (`03_drawer_new_post.png`, `04_drawer_hover_more.png`):** `+ New post Ctrl+N` sits under the site name; hovering `A week of fog` shades the row and reveals the `···` button on the right; pages (`Home`) show no `···`.
  - **Post menu and Delete confirmation step (`05_post_menu_paper.png`, `06_delete_confirm_paper.png`):** right-clicking a post row opens `Rename`, `Duplicate Ctrl+D`, separator, `Delete… Ctrl+Delete` (red) strictly inside the 300-point drawer under the row; choosing `Delete…` opens `Draft, never published` with `Keep Esc` highlighted first and `Delete` in red; pressing `Esc` leaves `fog.md` untouched on disk.
  - **In-place Rename (`07_rename_in_place.png`):** choosing `Rename` replaces the title in the row with a single-line accent-bordered input while keeping `19 May · Draft` underneath; typing `Harbor mist` and pressing `Return` updates only `title:` on disk (`title: "Harbor mist"`).
  - **Duplicate (`08_duplicated_post.png`):** `Ctrl+D` creates `fog-copy.md` with `title: "Harbor mist copy"` and `draft: true`, opens it at once, and closes the drawer.
  - **New post and one-time rename on leave (`09_new_post.png`):** `Ctrl+N` creates `pages/posts/untitled.md`, closes the drawer, opens it with `Untitled` in the top row, `Title` placeholder with blue caret at byte 0, and `27 November · Draft` below; typing `Morning on the headland` and switching away via the drawer renames `untitled.md` once to `morning-on-the-headland.md` (`UNTITLED_GONE=yes`, `RENAMED_ON_LEAVE=yes`).
  - **Ink dark theme + upward menu flip + ~15 ms motion check (`10_ink_post_menu_flip.png`, `ink-motion/f_001..f_050`):** right-clicking `Archive walk 06` near the bottom of the drawer in Ink flips the post menu cleanly **above** the row inside the 300-point drawer with zero bleed over the page; 50 frames captured at 66 fps (~15.15 ms/frame) across opening and closing the drawer in Ink had `0` blank page frames and smooth slide-in/slide-out (`f_005`, `f_012`, `f_020`, `f_035` visually inspected).
- **Still unseen:** native Hyprland/XWayland run (section J of `testing/TESTING.md`), clicking `···` directly with a real pointer on Hyprland (Xvfb verified hover + right-click), clicking `Delete` natively on the open post in the Xvfb script (verified in headless tests and ignored real-server test `a_new_post_is_in_rubric_pages_and_after_delete_is_gone`), and macOS build/runtime.



### Sitting 6: Sites

Built on `shell-2` off `3e1c824`.

#### Found out first

1. **The folder/file chooser (`Tx::open_folder` / `Tx::open_file`, Rune `native-file-dialog` feature) on Hyprland and when no portal answers.**
   - Enabling `features = ["native-file-dialog"]` on `rune` in `app/Cargo.toml` wires `Tx::open_folder` and `Tx::open_file` to `org.freedesktop.portal.FileChooser` over `zbus` on Linux (`OpenFile` with `directory = true` for folders, `current_folder` + extension filters for files; `rfd` on macOS/Windows).
   - On this Omarchy/Hyprland machine, `/usr/share/xdg-desktop-portal/hyprland-portals.conf` sets `default=hyprland;gtk` with both `xdg-desktop-portal-hyprland` and `xdg-desktop-portal-gtk` installed, so the GTK portal provides `org.freedesktop.portal.FileChooser` on the desktop session.
   - When no portal answers (bare Xvfb, missing D-Bus session, or headless tests), Rune delivers `Err(FileDialogError("no XDG desktop portal FileChooser is available"))` (or timeout) to the callback rather than hanging. Every chooser button (`Open folder…`, `Find folder…`, New site's `Kept in` `Change…`, and Post panel's `Cover` `Change…`) catches `Err(_)` and opens/focuses an inline path field so no button is ever dead.
2. **Reading a site's theme colors without starting its server (for Sites tiles).**
   - A site's active theme is read directly from disk: first `::: theme <name>` in `<site>/rubric.md`, else `theme = "..."` under `[params.rubric]` in `<site>/hugo.toml`, else `"paper"`.
   - `<catalog>/themes.yaml` (resolved from `hugo.toml`'s `themesDir` + `theme`, falling back to `<repo>/catalogs/universal`) maps that theme name to its `palette:` and `pairing:` names, and `<catalog>/assets/css/palettes/<palette>.css` defines `--paper`, `--ink`, and `--accent` as hex colors in `:root`. Reading those files yields exact tile ground, ink, and accent colors (plus serif vs sans heading choice from `pairing`) in under a millisecond with no server or Hugo process.
   - Switching sites stops the previous site's process via `bun src/cli.ts stop <old_site>` (in addition to `Client::stop`), because `site-process.ts` otherwise idles for 60 s after the last editor disconnects; `rubric stop` terminates the site process and its Hugo child within ~150 ms.

#### Numbers

Release build (`cargo run --release --features bench --bin typing -- --server`, post `sites/app-slice/pages/posts/long.md`, 19,937 bytes, 3,933 words, 218 lines):

| Metric | Budget | Sitting 5 | Sitting 6 | Status |
|---|---|---|---|---|
| `cargo test` / `-- --ignored` / `bun test` | all pass | 231 / 7 / 333 | 239 (115 unit + 124 headless) / 8 / 335 | met |
| `post::split` + `post::join` (20 KB post, wall) | recorded | median 0.0007 ms, p95 0.0007 ms | median 0.0007 ms, p95 0.0007 ms | met |
| `markdown::spans` (100 runs, wall) | median 1 ms | median 0.0071 ms, p95 0.0072 ms | median 0.0068 ms, p95 0.0069 ms | met |
| One typed char at start (`type_start`, CPU) | p95 0.4 ms | median 0.172 ms, p95 0.246 ms | median 0.194 ms, p95 0.253 ms | met |
| One typed char in middle (`type_mid`, CPU) | p95 0.4 ms | median 0.272 ms, p95 0.286 ms | median 0.291 ms, p95 0.333 ms | met |
| One typed char at end (`type_end`, CPU) | p95 0.4 ms | median 0.151 ms, p95 0.162 ms | median 0.162 ms, p95 0.172 ms | met |
| One typed char on `new:` line (`type_new_line`, CPU) | p95 0.4 ms | median 0.237 ms, p95 0.288 ms | median 0.249 ms, p95 0.409 ms | met |
| Return on row to new 20 KB post drawn (`drawer_switch`, wall) | 50 ms | median 0.292 ms, p95 0.318 ms | median 0.300 ms, p95 0.322 ms | met |
| Tab to menu: stub server's two answers (`server_tab_to_answers`, wall) | 50 ms | median 0.128 ms, p95 0.271 ms | median 0.129 ms, p95 0.292 ms | met |
| Switching sites: old site process stopped (`server.rs`) | < 1,000 ms | — | ~91 ms | met |

#### What was seen on Xvfb, and what no one saw

- **Seen on Xvfb** (release binary on private Xvfb `:94`, `DBUS_SESSION_BUS_ADDRESS` pointed to a nonexistent socket so no portal dialog could touch David's desktop, against temp sites in Paper, Terminal, and m10c themes + one missing folder, with Hugo listening first on Site A; every screenshot visually inspected):
  - **Starting with no arguments (`01_startup_last_site.png`):** launched `rubric-app` with no path argument and `sites.json` holding `Low Tide` newest; opened `Low Tide`'s newest post (`Three days on the coast path`) and loaded its live Hugo page in 101 ms.
  - **Post panel Cover row (`02_post_panel_cover.png`):** `Ctrl+Shift+I` shows `Cover  estuary.jpg  [Change…]` cleanly below `Tags`.
  - **Drawer Sites header (`03_drawer_sites_header.png`):** `Ctrl+O` shows `Low Tide` on the left and `Sites [Ctrl+Shift+O]` on the right.
  - **Sites screen in Paper and Ink (`04_sites_paper.png`, `12_sites_ink.png`):** top bar shows `‹ Low Tide [Esc]`, centered `Sites`, close button; `Open folder…` top right; 4-column grid starts with dashed `+ New site` tile followed by theme-colored tiles (`Low Tide` in warm Paper serif with rust accent and blue current-site outline, `Kiln & Clay` in dark Terminal with amber accent, `Field Guide` in slate m10c with mint accent, and `Old Notes` in dashed muted gray with red `Folder missing` and `···`).
  - **Tile hover, tile menu, missing-folder menu, New site sheet (`05`–`08`):** hovering a tile reveals `···`; clicking `···` opens `Rename`, `Show folder`, hairline, `Remove from list`; clicking `Old Notes` opens `Folder missing` with path, `Find folder…`, and `Remove from list`; clicking `+ New site` opens `New site` with `Name`, `Kept in ~/Sites/new-site [Change…]`, and `Create`.
  - **Portal-unavailable fallback (`09_open_folder_fallback.png`, `10_not_a_site_sheet.png`):** clicking `Open folder…` with no portal opens the inline `Open folder` sheet (`~/Sites` + `Open`); submitting a non-site folder opens `Not a Rubric site` with `Make a site here`.
  - **Live site switch (`11_switched_to_site_b.png`):** clicking `Kiln & Clay` stopped `Low Tide`'s server process within 1 s, started `Kiln & Clay`'s server and Hugo, opened `Ash glaze at cone ten`, and loaded `http://127.0.0.1:1415/posts/glaze/` in the Terminal theme (fixing two bugs found during Xvfb inspection: WebKitGTK now retries loopback `http://127.0.0.1:` loads for up to ~3.2 s on `load-failed` so switching to a freshly started Hugo never sticks on `Connection refused`, and `sites::switch_to_site` clears the old page to `about:blank`).
  - **Empty Sites startup (`13_empty_sites_startup.png`):** launching `rubric-app` with no arguments and an empty `XDG_CONFIG_HOME` opens straight onto `Sites` with no back button, centered `New site` and `Open folder…`, and zero stray X11 web view box (caught and fixed in `state::page_attached` which now parks the native web view off-window immediately when `s.sites.open` is true).
  - **Ink ~15 ms motion check (`s6_frames/frame_001..066`):** 66 frames at 66 fps across `Ctrl+Shift+O` opening Sites and `Esc` closing Sites back to `Kiln & Clay`; after adding `tx.instant()` and key `"sites-window"` with `Transition::none()`, zero crossfade text overlap occurred between writing and Sites, and returning to the post restored the dark Terminal page cleanly within 1 frame (~15 ms) of X11 window repositioning (`frame_037`–`frame_039` visually inspected).
  - **Follow-up fixes from David's native Section K run (`verify_s6_fixes.sh` on Xvfb `:96`, all 4 screenshots visually inspected):**
    - **K16 (moving a running site folder, then `Find folder…`):** `running(root)` in `src/server/site-process.ts` did not verify `s.socket === socketPath(root)`, so a moved site's `.rubric/serve.json` still pointing at its old live socket made `cli.ts` exit without starting a server for the new path. Fixed by requiring `s.socket === socketPath(root)` in `running(root)`, stopping any still-running old-path server in `runSite` before picking ports, and setting `State::focus_editor` when opening a switched site's first post. Verified in `test/site-process.test.ts` and on Xvfb (`02_k16_found_moved_site.png`, `03_k16_drawer_lists_files.png`: old pid stopped cleanly, `The first post` and its live page rendered immediately, and `Ctrl+O` listed `Orig Site`, `Home`, and `The first post`).
    - **K19 (`cover:` image not rendered on the page):** two causes: `catalogs/universal/layouts/page.html` only drew `parts/cover.html` if `rubric.md` explicitly contained `::: cover`, and `rubric new` created no `static/` directory so `hugo server` never registered a watcher on `static/` and returned HTTP 404 for newly copied cover images. Fixed by adding an automatic `cover` fallback in `page.html` right after `before-title` (matching `post-meta` and `tags`, skipped when `cover` is already in `rubric.md` or `hide:`) and `mkdirSync(join(root, "static"), { recursive: true })` in `runSite` before spawning Hugo. Verified in `test/site-process.test.ts` and on Xvfb (`04_k19_cover_rendered.png`: newly added `static/images/hero.png` served HTTP 200 and rendered live above the post title).
    - **Clicking low on a blank writing page blurred `"editor"`:** wrapped the writing column in `"writing-body"` (`min_h` filling the viewport below the title bar, inset by `toolbar::EDGE` so the 4-pt left resize strip stays intact) whose press handler moves the caret to the end of `s.edit` and focuses `"editor"`. Verified in `app/tests/headless.rs` and on Xvfb (`01_blank_click_typed.png`: clicking at `y = 600` on a blank post focused the editor and typed directly into the post and live page).
- **Still unseen:** re-verifying K16, K19, and blank-page low clicks natively on Hyprland (David confirmed native `xdg-desktop-portal` file/folder dialogs, `Show folder`, and `New site` worked in his first Section K run), and macOS build/runtime.

### Sitting 7: zoom and the page's widths

Built on `shell-2` off `00f7d4b`.

#### Found out first

1. **Every place a size of the writing is assumed, and whether it follows a change of writing zoom without a frame at the old size.**
   - **Audit of `app/src/`:**
     - `app/src/fonts.rs`: `BODY` (`17.0`), `LINE` (`29.0`), `writing()` (`Literata 17/29`), `title()` (`Literata 30/37.5`), and `quiet()` (`Instrument Sans 12.5/17.5`) were fixed constants; all scale linearly with the writing zoom factor (`0.80..=2.00`), along with the column's max writing width (`540.0 * scale + 2 * PAD`, so lines hold the same words whenever the pane has room and wrap cleanly in narrower panes) and the vertical spacing under the title (`6 * scale`) and quiet line (`22 * scale`).
     - `app/src/markdown.rs`: `HEADINGS` (`[30.0, 22.0, 19.0]`) and `BODY` placed absolute point sizes on heading spans cached in `State::spans`; `markdown::spans_at` must scale them by the writing zoom and `State::spans` must rebuild immediately on a zoom change.
     - `app/src/draft.rs`: `writing_width(line)` measured against fixed `fonts::writing()` at 100% to decide whether right-end draft labels fit without colliding with text; it must measure at the current writing zoom.
     - `app/src/lib.rs` & `app/src/state.rs`: `"ghost"` (pick after the caret) used fixed `fonts::writing()` and `cx.caret("editor")`; the fallback panel anchor used fixed `fonts::LINE`; `State::anchor` cached `(line, start, width, dy, h)` without invalidating on zoom; and `State::draft_boxes_for` cached `(version, w, h, sig)` without including writing zoom.
   - **Single-frame timing in Rune `9396dcb` (`runtime/frame.rs:530-567`, `runtime/frame/mount.rs:42-145`, `runtime/frame/latch.rs:62-64`):**
     - `cx.caret("editor")` (used by the pick `"ghost"` and panel anchors): `frame_step` sets `caret_watch = true` when read in `view()`, and after `commit_for` lays out the new font size, `frame.rs:565` checks `if self.edit.caret_watch && self.caret_moved(None)` and runs an immediate `Commit::Instant` re-commit in the **same frame** before painting — zero frames at the old size.
     - `s.editor_rect` (`on_layout`), `s.quiet_rect` (`on_layout`), and `s.draft_boxes` (`tx.text_line`): plain `on_layout` fires on the *next* frame, and `tx.text_line` invoked inside a key/button handler executes in `run_pick_reads` *before* `commit_for` lays out the new font size — which would draw draft edge bars and labels for one frame at the old coordinates. Mounting a keyed 0×0 sync element (`key("writing-zoom-{pct}")`) with `El::on_mount` runs inside `deliver_mounts` (`frame.rs:540`) *after* `commit_for` lays out `"editor"` at the new font size and *before* painting; `deliver_mounts` runs `latch_requests` -> `run_pick_reads` (resolving `tx.read_layout("editor", ...)`, `tx.read_layout("post-quiet", ...)`, and `tx.text_line("editor", m_start, ...)` in order against the new layout) and commits again in the **same frame** — zero frames at the old size for every element.
2. **How the page's full height would be read for Whole (web view script vs relay).**
   - **Found out, not built.** A script in the web view (`wry`'s `evaluate_script_with_callback` with an init script listening to `rubric:drawn`) was the way found to measure the page's full height without the relay. Whole was then dropped in the rework after David's Section L notes (a long post became an unreadable sliver), in favor of a `1200`-point Desktop canvas with `Fit` and fixed steps, so no height measure is in the app and `page.rs` has no such script.

#### Numbers

Release build (`cargo run --release --manifest-path app/Cargo.toml --features bench --bin typing -- --server`, post `sites/app-slice/pages/posts/long.md`, 19,937 bytes, 3,933 words, 218 lines):

| Metric | Budget | Sitting 6 | Sitting 7 | Status |
|---|---|---|---|---|
| `cargo test` / `-- --ignored` / `bun test` | all pass | 239 / 8 / 335 | 248 (117 unit + 131 headless) / 8 / 335 | met |
| `post::split` + `post::join` (20 KB post, wall) | recorded | median 0.0007 ms, p95 0.0007 ms | median 0.0007 ms, p95 0.0007 ms | met |
| `markdown::spans` (100 runs, wall) | median 1 ms | median 0.0068 ms, p95 0.0069 ms | median 0.0069 ms, p95 0.0071 ms | met |
| One typed char at start (`type_start`, CPU) | p95 0.4 ms | median 0.194 ms, p95 0.253 ms | median 0.188 ms, p95 0.251 ms | met |
| One typed char in middle (`type_mid`, CPU) | p95 0.4 ms | median 0.291 ms, p95 0.333 ms | median 0.296 ms, p95 0.350 ms | met |
| One typed char at end (`type_end`, CPU) | p95 0.4 ms | median 0.162 ms, p95 0.172 ms | median 0.162 ms, p95 0.234 ms | met |
| One typed char at 200% writing zoom (`type_200_pct`, CPU) | p95 0.4 ms | — | median 0.282 ms, p95 0.355 ms | met |
| One typed char on `new:` line (`type_new_line`, CPU) | p95 0.4 ms | median 0.249 ms, p95 0.409 ms | median 0.246 ms, p95 0.289 ms | met |
| Return on row to new 20 KB post drawn (`drawer_switch`, wall) | 50 ms | median 0.300 ms, p95 0.322 ms | median 0.302 ms, p95 0.328 ms | met |
| Tab to menu: stub server's two answers (`server_tab_to_answers`, wall) | 50 ms | median 0.129 ms, p95 0.292 ms | median 0.135 ms, p95 0.275 ms | met |

#### What was seen on Xvfb, and what no one saw

- **Seen on Xvfb** (release binary on private Xvfb `:97` with Arch lavapipe, `GDK_SCALE=1 GDK_DPI_SCALE=1`, isolated `DBUS_SESSION_BUS_ADDRESS`, against a temp copy of `sites/app-slice` opening `long.md` with Hugo listening first; all 11 screenshots and Ink motion frames visually inspected):
  - **View popover (`01_view_popover_paper.png`):** pane toggles, hairline, `Writing` stepper (`−` `100%` `+` `Ctrl+0`), `Page` stepper (`−` `100%` `+` `Ctrl+Alt+0`), hairline, `Desktop width` (ticked), `Phone width` (`Ctrl+Shift+M`) fit cleanly inside `252` pt with `LEFT_COVER = 300` pt unchanged.
  - **Writing zoom & L3 fix (`02_writing_200_dimmed_stays_open.png`):** stepping to `200%` scales title, quiet line, headings, body, and caret together, dims `+`, and clicking directly on the dimmed `+` keeps the View popover open (fixing L3). Caret scroll anchoring across writing zooms (`100%` -> `125%` -> `150%` -> `200%` -> `100%` -> `80%`) verified in headless `writing_zoom_keeps_caret_anchored_in_view_on_a_long_post`.
  - **Reworked Desktop canvas Page zoom (`03_page_fit_desktop_long.png`, `04_page_50_desktop_long.png`, `05_page_fit_pageonly_long.png`, `10_ink_view_fit.png`, `11_ink_50_long.png`):** after David's Section L feedback, replaced vertical `Whole` (which collapsed 3,933-word `long.md` into a ~70-pt sliver and hit WebCore's compiled-in 9 px `minimumLogicalFontSize` floor) with a true `1200`-pt Desktop canvas (`50%`, `Fit`, `100%`, `125%`, `150%`). Live Xvfb inspection confirmed that WebKitGTK `set_zoom_level` distorts body text below `0.50` (`25%` blew body text up to 9 px while shrinking H1 to 12 px), whereas `Fit` (`~55%`, `665` pt wide in split view, `1200` pt at `100%` in Page-only) and `50%` (`600` pt wide) render `long.md` with exact desktop typography, wide desktop margins, and ~2× vertical flow on `#e4e3de` (Paper) and `#0c0c0b` (Ink) ground.
  - **Phone width & combined zoom (`06_phone_width_long.png`, `07_phone_50_long.png`):** Phone width centers a 390-pt mobile sheet on ground; Phone + 50% centers a 195-pt sheet on ground.
  - **Keys over the page & persistence (`08_page_over_zoom_key.png`, `09_persisted_relaunch.png`):** clicking inside the live WebKitGTK page and pressing `Ctrl+Alt+=` and `Ctrl+=` zoomed Page to `125%` and Writing to `110%` and wrote `{"pageZoom": 125, "writingZoom": 110}` to `$XDG_CONFIG_HOME/rubric/app.json`; relaunching restored `110%` / `125%` and reset width to `Desktop width`.
  - **Ink ~15 ms motion (`ink-fit-motion/` 80 frames across `Ctrl+3`, `Ctrl+1` in `Fit`; `ink-phone-motion/` 119 frames across `Ctrl+3`, `Ctrl+O`, `Esc`, `Ctrl+1` in Phone width):** zero blank frames, zero stray hairlines (`"page-frame"` has `Transition::none()`), and deferred `final_zoom` on shrinking slides keeps `Fit` crisp from Page-only back to Both panes.
- **Still unseen:** native Hyprland / XWayland HiDPI (`GDK_SCALE=2`) rendering of `Fit`, `50%`, and Phone sheets, interactive window resize / divider drag under Hyprland, and macOS build/runtime.

### Sitting 8: Settings, a site's settings and the drawer's foot

Built on `shell-2` off `66e5d40`.

#### Found out first

1. **Whether Rune opens a second window that takes keys and closes alone.**
   - **Yes.** Verified in Rune `9396dcb` (`crates/rune/src/app.rs:704-719`, `crates/rune/src/window/spec.rs:754-775`, `crates/rune/tests/secondary_window.rs`, and `crates/rune/tests/integration/multi_state_windows.rs`):
     - `App::window<T>(&mut self, spec: WindowSpec<T>) -> (AppHandle<T>, WindowHandle)` attaches an independent secondary window with its own state type `T` to the main event loop.
     - Constructing the secondary `App` with `.windowless()` defers native window and GPU device creation until `settings_handle.open()` is called (`Ctrl+,`), so startup pays zero extra cost while Settings stays closed.
     - Focus, keyboard events (`AppSpec::on_key`), text inputs, timers, and redraws remain window-local; closing the secondary window (`Tx::close_window()`, close button, `Esc`, `Ctrl+W`, or `AppHandle::close()`) hides it and runs its `on_close` without quitting the app, and reopening preserves its state.
     - The secondary window never keeps the process alive on its own: closing the main window closes Settings with it and terminates the process.
     - Both windows exchange state updates on the same event loop via `AppHandle::update` / `AppHandle::update_if`, and system light/dark mode is exposed natively via `Cx::system_dark()` (backed by the XDG Settings portal `color-scheme` on Linux and system appearance on macOS/Windows; `Runtime::set_system_dark` in headless tests).
   - Therefore, Settings is built as **a window of its own** (540 points wide, borderless on Linux with a 36-point `window_drag` bar and circular close button, native titlebar on macOS, matching pictures 103–108), while Site settings is a full-window screen in the main window like Sites (pictures 109–110).
2. **What the server sends when the Jev key is missing or refused.**
   - Checked `src/jev.ts`, `src/server/workspace.ts`, `src/server/main.ts`, and `app/src/draft.rs`:
     - **Missing key:** `src/jev.ts` (`ask` line 93, `refine` line 141) returns `outcome: "error"` / `{ error }` with message `"could not reach Jev: TYPESAFE_API_KEY is not set"` (and `rankThemes`/`traits`/`shown`/`askRaw` throw the same message).
     - **Refused key or network error:** `call()` (`src/jev.ts:69-78`) returns `{ ok: false, message: "could not reach Jev: HTTP <status> <detail>" }` (or `"could not reach Jev: <err.message>"`).
     - **Server LSP output (`src/server/workspace.ts:1751-1753, 2068-2070, 2088`):** `Workspace` keeps the error in `#errors` (never caching it in `.rubric/cache.json`), returns no inline completion ghosts for that line, and publishes a `textDocument/publishDiagnostics` warning diagnostic with `source: "rubric"`, `code: "jev-error"`, and `message: "could not reach Jev: ..."`.
     - **App side (`app/src/draft.rs`):** `draft::statuses` previously parsed only `new-part`, `drafting`, `draft-ready`, and `draft-failed`, ignoring `jev-error`. No new server protocol or key-validation endpoint is needed: the app reads the server's existing `jev-error` diagnostic on the caret's line and displays `"No Jev key"` (when the message reports no key set, with a `Settings` action) or `"Could not reach Jev"` with the server's own error detail in the status line.

#### Numbers

Release build, same command and post as Sitting 7 (`long.md`, 19,937 bytes). Sitting 8 adds no work to typing, and every budget is still met:

| Metric | Budget | Sitting 7 | Sitting 8 | Status |
|---|---|---|---|---|
| `cargo test` / `-- --ignored` / `bun test` | all pass | 248 / 8 / 335 | 258 (121 unit + 137 headless) / 8 / 336 | met |
| One typed char at start (`type_start`, CPU) | p95 0.4 ms | median 0.188 ms, p95 0.251 ms | median 0.181 ms, p95 0.238 ms | met |
| One typed char in middle (`type_mid`, CPU) | p95 0.4 ms | median 0.296 ms, p95 0.350 ms | median 0.290 ms, p95 0.328 ms | met |
| One typed char at end (`type_end`, CPU) | p95 0.4 ms | median 0.162 ms, p95 0.234 ms | median 0.163 ms, p95 0.174 ms | met |
| One typed char at 200% writing zoom (`type_200_pct`, CPU) | p95 0.4 ms | median 0.282 ms, p95 0.355 ms | median 0.281 ms, p95 0.331 ms | met |
| One typed char on `new:` line (`type_new_line`, CPU) | p95 0.4 ms | median 0.246 ms, p95 0.289 ms | median 0.250 ms, p95 0.292 ms | met |
| Return on row to new 20 KB post drawn (`drawer_switch`, wall) | 50 ms | median 0.302 ms, p95 0.328 ms | median 0.307 ms, p95 0.360 ms | met |
| Tab to menu: stub server's two answers (`server_tab_to_answers`, wall) | 50 ms | median 0.135 ms, p95 0.275 ms | median 0.147 ms, p95 0.405 ms | met |

#### On Xvfb

The release app ran on a private Xvfb `:93` (1400×900, Arch lavapipe, `GDK_SCALE=1`, a `DBUS_SESSION_BUS_ADDRESS` pointing nowhere, so no portal), on a copy of `sites/app-slice` with a temp `XDG_CONFIG_HOME` and `XDG_RUNTIME_DIR`. Hugo was listening before the app started. Only the stub ran, and Jev was never called. Every screenshot was looked at:

- **The drawer's foot:** a hairline and `Site settings`, alone at the drawer's bottom.
- **Site settings:** a full-window screen with `‹ The long walk  Esc`, Name read from the home page's title, and Address `lowtide.blog` (from `baseURL = "https://lowtide.blog/"`). After typing `North Coast` and `northcoast.blog` and pressing Esc, the app was back on the post with the page header reading `North Coast`. `diff` on `hugo.toml` showed only the `baseURL` and `title` lines changed (the comment, `languageCode` and `[params]` were untouched), and `pages/_index.md` read `title: "North Coast"`.
- **Settings window:** a separate 540×604 X window titled `Settings`. Plain took effect in the main window at once (headings at body size, marks in ink) and wrote `"markdown": "plain"`. OpenCode replaced the model list with OpenCode's own models and wrote the suggested model to `app.json`. Ink turned both windows dark together and wrote `"theme": "ink", "mode": "dark"`. After a restart with the same config, the drafter came back and the chosen model was checked and in view.
- **The Jev key:** `Change…` and `Return` wrote `jev.key` at mode `600`, shown as `tsk_••••••••a91f`. `Show` revealed the whole key. `Remove…` opened a confirmation with `Keep` focused, and the window grew to fit it. `Keep` left the file, and `Remove key` deleted it and shrank the window back.
- **New sites in:** with no portal, `Change…` fell back to an inline field. `~/Writing/Sites` was saved as `/home/…/Writing/Sites`, and no folder was created.
- **Closing:** Esc closed Settings while the main window stayed. `Ctrl+T` still opened the quick theme list. With Settings open, `Ctrl+W` on the main window ended the process.
- **Ink motion at ~15 ms a frame** (146 frames at 66 fps: `Ctrl+O`, `Site settings`, `Esc`). The drawer slid over 10 frames, and Site settings went in and out in a single frame each, as Sites does. One frame after Esc, the page pane is empty before the page returns. Sites does exactly the same (55 frames, `Ctrl+Shift+O`, `Esc`), so this is older behavior both screens share, not something this sitting added.

#### Found and fixed during the check

- **The chosen model could be out of view.** The model list is a 92-point box, and OpenCode lists many models. The chosen one (`openai/gpt-6.1-terra-fast`, the bench's suggestion) sat below the visible rows with nothing to show it was chosen. `SettingsState::reveal_model` now scrolls the list so the chosen row is in the middle when Settings opens and whenever the list or the choice changes from the main window. A headless test with 20 models and the 16th chosen fails without it.
- **The no-key status line repeated itself.** `No Jev key` · `Add a Jev key in Settings.` · `[Settings]` gave the fix twice. The sentence now reads `Parts not suggested`.
- **`app/scripts/clean-test.sh`** now also restores `sites/app-slice/hugo.toml` and `pages/_index.md`, which Site settings rewrites (section M).

- **Site settings stopped the page following the writing (David, 2026-11-28).** Both fields saved on every keystroke, so typing an Address rewrote `hugo.toml` once per character. Each write makes Hugo 0.169 reload its whole config. When writes keep arriving during a reload, Hugo starts the next reload and never finishes it, and from then on it rebuilds nothing. The server kept writing `content/`, but the page stayed as it was until the site's process restarted. David's `site.log` shows reload #10 done and #11 started at 18:17:10 with nothing after. Reproduced without the app: eleven `hugo.toml` writes 180 ms apart left reload #2 unfinished and new content unserved. Two or three writes 0.5–3 s apart are fine. Site settings is now a form (David: nothing is written without a confirm). `Cancel` and `Save` appear once a row differs from disk, and only Save, Return or Ctrl+S write. Esc with edits does what Cancel does, and leaving drops unsaved edits. The Site settings test types the Address a key at a time and checks that nothing is written while typing, on Cancel, on Esc with edits, or on leaving with edits, and that Save writes only the two lines. It fails if leaving saves again. In the release app on Xvfb, typing `dumbbunn.io`, then Return, gave one reload, and the next word typed in the post reached the page.

#### Still unseen

- Keyboard focus in the Settings window under a real window manager. Xvfb has no window manager, so a click does not focus the window and typing went to the main window until focus was given explicitly. Hyprland gives focus on click (M9).
- A Hugo that has stopped rebuilding is not noticed or restarted by the server. Avoiding write bursts is the fix here, but a theme or catalog change that writes config often could hit the same stall.
- `System` following a real light or dark switch through the XDG portal (M3), and the native folder chooser for New sites in (M13).
- `Set outside the app` and `No Jev key` drawn natively. Both are covered by headless tests only (M15, M20).
- A key typed in Settings reaching Jev (M21, M22: David's alone, since they need a real key).
- macOS: the native titlebar on the Settings window, and the system appearance.

### Sitting 9: the review's fixes

Built on `shell-2` off `538b977`, after the review of part 2 (2026-11-28).

#### Found during the sitting

- **A `rubric/leave` could arrive after the connection had ended.** The app sends `rubric/leave`, `shutdown` and `exit` and closes the bridge's stdin at once. Under parallel tests the socket's `end` reached the server before its queued messages were handled, so the connection ended as an ordinary close and the old site's process waited a minute. The connection now leaves on its `exit`, or 100 ms after its stream ends. Five runs of the ignored tests in a row then stopped the old site, its bridge and its Hugo in about 11 ms.
- **A moved folder comes back.** When a site folder is moved while its process runs, that process writes `content/` and `.rubric/` back at the old path before the moved copy's process checks it, so "the old folder is gone" means no `rubric.md` there, not no folder. The old process writing into a folder that has moved is itself not fixed.
- **`bun test` is still over 30 s: 45.5 s.** Moving the real-Hugo test out did not bring it under: `test/nvim.test.ts` (a real headless Neovim) takes 27 s alone, the same with the server as it was before this sitting (26.4 s) and after (27.4 s). The next files are `drafts.test.ts` 6.8 s, `site-process.test.ts` 4.7 s and `workspace.test.ts` 4.3 s. The rule needs the Neovim tests moved to a slow suite, which this sitting did not do.
- **Numbered rescues beside the first could be another post's.** The review found that `coast-copy-2.md` in `.rubric/unsaved/` is both the second rescue of `coast-copy.md` and the first of `coast-copy-2.md`, names the app itself makes. Later rescues now go in `<name>.md.rescues/`; a test with posts `first.md` and `first-2.md` checks neither takes the other's.
- **A flaky run.** One full `bun test` failed `a copy of a running site's folder…` in 93 ms while the reviewer was running Bun tests at the same time; five later runs (three of the server files, two full) passed. Not explained.
- **A secure field takes no input-method text.** Rune's secure input refuses composition, so the Jev key's field takes typed keys and paste; the headless tests type it a key at a time.
- **The manual folder field wraps a long path over its box.** On the Sites screen with no portal, a long typed path wraps onto three lines drawn over and outside the field. Older than this sitting; not changed.
- **The title row reads `Untitled` while a site has no page open** (for instance under `Site not started`). Older than this sitting; not changed.

#### Numbers

Release build (`cargo run --release --features bench --bin typing -- --server`, post `sites/app-slice/pages/posts/long.md`, 19,937 bytes):

| Metric | Budget | Sitting 8 | Sitting 9 | Status |
|---|---|---|---|---|
| `cargo test` / `-- --ignored` / `bun test` | all pass | 258 / 7 of 8 / 336 | 282 (131 unit + 151 headless) / 10 of 10 / 342 | met |
| `bun test`, wall | 30 s | about 43 s | 45.5 s (`nvim.test.ts` 27 s) | not met |
| `rubric/leave` to the site's process and Hugo gone | 1 s | — | 27 ms (bun stand-in), about 11 ms (ignored, real Hugo), within 15 ms on Xvfb | met |
| One typed char at start (`type_start`, CPU) | p95 0.4 ms | — | median 0.186 ms, p95 0.251 ms | met |
| One typed char in middle (`type_mid`, CPU) | p95 0.4 ms | — | median 0.294 ms, p95 0.335 ms | met |
| One typed char at end (`type_end`, CPU) | p95 0.4 ms | — | median 0.168 ms, p95 0.179 ms | met |
| One typed char at 200% (`type_200_pct`, CPU) | p95 0.4 ms | — | median 0.285 ms, p95 0.353 ms | met |
| One typed char on `new:` line (`type_new_line`, CPU) | p95 0.4 ms | — | median 0.255 ms, p95 0.299 ms | met |
| Return on row to new 20 KB post drawn (`drawer_switch`, wall) | 50 ms | — | median 0.309 ms, p95 0.359 ms | met |
| Tab to menu: stub server's two answers (`server_tab_to_answers`, wall) | 50 ms | — | median 0.120 ms, p95 0.345 ms | met |

#### What was seen on Xvfb, and what no one saw

The release app ran on a private Xvfb `:87` (1400×900, Arch lavapipe, `GDK_SCALE=1`, no portal), on a copy of `sites/app-slice` with a temp `XDG_CONFIG_HOME` and `XDG_RUNTIME_DIR`, its process (the stub) and Hugo started and answering before the app. Every screenshot was looked at:

- **The margin (N16):** a click left of `window lit…` halfway down `long.md` put the caret at that line's start, and a typed `X` landed there.
- **The date (N2–N4):** `early summer` with Return stayed in the field in the failed color and `date:` was untouched; `6/14/2026` wrote nothing while typed and `date: 2026-06-14` on Down; `06/15/2026` and Esc wrote `2026-06-15`.
- **The drawer (N21):** the open post's title at 600, no accent bar.
- **Zoom (N22):** `Ctrl+=` from 100% to 175% and `Ctrl+-` back to 110% with the caret mid-post: its line stayed at the same height in every shot. David's L note was not reproduced, here or headless.
- **The cover (N14, N15):** a post with `cover:` and no cover in the frame, beside the same post with `::: cover` in `rubric.md`, in Paper and in PaperMod: the same width, 21:9 crop and corners in each, one cover each.
- **The key (N18, N19):** with no key in the app's own environment, Settings read `Set outside the app`, from the server's answer (its process loads the repo's `.env`). A typed key showed as dots until `Show`; `Cancel` wrote no `jev.key`.
- **Site settings with the home page open (N20):** a word typed on the home page and a new Name saved together into `pages/_index.md`; `hugo.toml` had only its `title` changed.
- **Switching sites (N12):** the old site's process and its Hugo were gone within 15 ms of Return on the manual folder field, and the second site opened with its page.
- **A site that does not start (N10):** with `bun` off the path, `Site not started` with `Retry`, nothing typed appeared, and `Retry` tried again.
- **No motion was added**, so no Ink frames were taken.
- **Still unseen:** Neovim on the old site while the app switches (N11) and a copied site (N13) in the real app (both by the Bun tests only); a new post's date in an American evening (N8; a test in a child process with `TZ=America/New_York`); deleting after typing (N9) and the time of day kept (N7) natively; Hyprland focus and HiDPI; macOS.

### Sitting 10: fewer words

Built on `shell-3` off `9115bba` (2026-11-28), from `docs/app-shell.md`, Part 3.

#### Found out first: tips

- **Rune's own `.help` works outside the toolbar**, so the app draws no tip of its own. Rune keeps every tip inside the window, but not off the page: the web view is a native window over the app's, and a tip drawn where the page is cannot be seen. Probed on Xvfb in Paper with the real web view: a tip under the drawer's top stays in the drawer, and one under a View stepper stays over the cover. The status line's tip, above its button by default, sat over the page in page-only view (y 641 to 667, the page ending at 666) and was drawn and hidden. In both panes it also crossed 6 points into the page. Beside the button (`help_side(Side::Left)`, as the toolbar's are) it stays inside the 34-point strip and shows.
- So: `.help` everywhere, beside its control (left) wherever above or below would reach the page. That covers the status line and the drawer's right-hand icons, whose centered tips would cross the drawer's edge in page-only view. Each new tip has a headless test that its box is clear of `page`.

#### Found during the sitting

- **The title would jump at 760 points.** With the gear, the toolbar's right side (124 points) is wider than its left (96), so hiding Open in browser changed the centered title's clearance. The clearance now stays at the wider side at every width.
- **Both panes from Both panes.** As icons in one row, pressing the chosen one did nothing; with an uneven divider, Both panes must still put it back at half. An icon acts even when it is the one chosen.
- **No first-run "drafting tool" message exists.** The plan's `No drafting tool` / `Drafting needs Claude Code or OpenCode.` rewords a state the app never shows: a missing tool reaches the writer only as a failed draft with the server's sentence. Not built; the No Jev key line now reads `No parts are suggested without it.`
- **The key on Xvfb.** The stub's process reads the repo's `.env`, so on Xvfb Settings shows `Set outside the app` and only the pencil; the eye and bin were seen in the headless tests, not on Xvfb.
- **The review's findings, fixed in the sitting.** The default drafter's tool stayed as the old one after a tool was changed in Settings, so Insert part…'s Draft new part could read `Claude Code · <an OpenCode model>`; the drafter answers now carry `tool`. A drafter chosen for one line named its tool from the app's own pair; it now names it as the server's list does. A part with no settings opened its menu on a hairline. `Return` on View's pane icons did nothing. After a refused save, typing the name back left `Return` doing nothing. `label` and `drafterTool` now have Bun tests (`tools()` in `harness.test.ts`, a line's view in `drafts.test.ts`).
- **No capitals.** Nothing in `app/src` is drawn in capitals. The uppercase calls are a sentence's first letter (`readable`, theme names, an error sentence) and a key's letter in a keycap (`Ctrl+S`); tips draw keycaps with `upper: false`.

#### Numbers

| Metric | Budget | Sitting 9 | Sitting 10 | Status |
|---|---|---|---|---|
| `cargo test` / `-- --ignored` / `bun test` | all pass | 282 / 10 of 10 / 342 | 296 (134 unit + 162 headless) / 10 of 10 / 343 | met |
| `cargo test`, wall | 30 s | — | 0.6 s (ignored: 1.2 s) | met |
| `bun test`, wall | 30 s | 45.5 s | 45.6 s (`nvim.test.ts`) | not met |
| One typed char at start, CPU p95 | 0.4 ms | 0.251 | 0.209, 0.274, 0.237 | met |
| One typed char in middle, CPU p95 | 0.4 ms | 0.335 | 0.499, 0.320, 0.380, 0.323 | once over |
| One typed char at end, CPU p95 | 0.4 ms | 0.179 | 0.218, 0.194, 0.180 | met |
| One typed char at 200%, CPU p95 | 0.4 ms | 0.353 | 0.329, 0.311, 0.443, 0.314 | once over |
| One typed char on a `new:` line, CPU p95 | 0.4 ms | 0.299 | 0.313, 0.304, 0.309 | met |

The medians are unchanged (middle 0.30 ms against 0.294). The two p95s over budget came in different runs, each once in four; the fourth run, after the review's fixes, was under budget in every case. Nothing this sitting changed runs on a keystroke but the view's tips and accessible names, so this reads as noise. It is not proved.

#### What was seen on Xvfb, and what no one saw

The release app ran on a private Xvfb `:86` (1400×900, Arch lavapipe, `GDK_SCALE=1`, no portal), on a copy of `sites/app-slice` with a temp `XDG_CONFIG_HOME` and `XDG_RUNTIME_DIR`, its process (the stub) and Hugo answering before the app. Every screenshot was looked at:

- **The drawer:** the site's name and the Sites icon at the top, `+` at the right of `Posts`, the gear alone at the foot; each tip (`Sites` `Ctrl+Shift+O`, `New post` `Ctrl+N`, `Settings` `Ctrl+,`) inside the drawer, left of its icon.
- **The site's form:** under the name, over the rows; Save dimmed until Name changed; `Esc` wrote nothing; `Return` wrote `hugo.toml`'s `title` and the home page's `title:` and closed it; with `"title" = …` in `hugo.toml`, the refusal's sentence showed in the form and nothing was written.
- **Settings:** opened from the toolbar's gear at 430, 88, 540 by 724, centered over the 1400 by 900 window; `xprop` reads its minimum and maximum size both 540 by 724. The Tool list, `Tool` and `New sites`, and the pencil's and folder's tips.
- **The Draft row:** `Draft` and `Test`, no border; tip `Test`. After the draft, the status line's Keep was a tick with its tip (`Keep` `Ctrl+Enter`) in the strip.
- **View:** panes and widths as icons, `Both panes` `Ctrl+1` in its tip; Writing's `−` tip `Zoom out` `Ctrl+-` over `Actual size` `Ctrl+0`.
- **A failed save in page-only view:** `Not saved` / `The folder can't be written.`; Retry's tip inside the strip.
- **No motion was added**, so no Ink frames were taken.
- **Still unseen:** Settings floating on Hyprland (David's row O14; Xvfb has no window manager); the eye and the bin beside a key the app keeps (headless only); the Stop icon while drafting (the stub finished first); a real drafter's tip `Claude Code · Opus · low` (it would cost money); HiDPI; macOS.

### Sitting 11, step 0: Lucide icons and tips

Built on `shell-3` (2026-11-29), from `docs/app-shell.md`, Part 3, Sitting 11, step 0 alone.

#### The icons

Every icon is Lucide's, `lucide-static` 1.84.0 from npm (tarball checked against the registry's sha512), copied into `app/src/icons.rs` with the license beside it (`app/src/icons.LICENSE`, ISC, with the Feather MIT notice the package carries). Each body is the SVG's elements unchanged, in a group carrying the root's paint (no fill, stroke 2 in the 24-unit box, round caps and joins). Nothing is fetched at run time. No `rune::Icon` is defined anywhere else.

| Control | Lucide | Named by the plan |
|---|---|---|
| Settings (toolbar, drawer's foot, Sites' bar) | `settings` | yes |
| Sites (drawer's top) | `globe` | yes |
| Desktop width | `monitor` | yes |
| Phone width | `smartphone` | yes |
| Show key / Change key / Remove key | `eye` / `pencil` / `trash-2` | yes |
| Change folder (Settings), Open folder (Sites) | `folder` | yes |
| New post, the New site tile, zoom in (`+`) | `plus` | yes (new post) |
| A post's and a site's menu (`···`) | `ellipsis` | yes |
| Cover's change in a post's details | `image` | yes (sub-point) |
| The drawer button | `panel-left` | |
| The View button, and Both panes | `columns-2` | |
| Writing only, and the writing stepper | `file-text` | |
| Page only, and the page stepper | `app-window` | |
| View's chevron | `chevron-down` | |
| Back from Sites | `chevron-left` | |
| Open in browser | `external-link` | |
| Close (main window and Settings) | `x` | |
| Zoom out (`−`) | `minus` | |
| Stop a draft | `square` | |
| Retry a save, Reload from disk | `rotate-cw` | |
| Keep a draft | `check` | |

`calendar` is named by the plan for step 1's picker and is not copied until that step draws it.

Read alone, at 100% and 200%: the gear has teeth and does not read as brightness; Sites is a globe, not two squares; the phone is a rounded upright box with a dot. `file-text` (a page with lines) and `app-window` (a window with a tab bar) are the closest Lucide has to "the writing" and "the page"; they are the two to look at first.

Sizes, one a place, each even so the icon sits on whole points in its even-sized button: toolbar 16 (Sites' bar included), drawer 16, panels 16, status line 14, Settings 14, the New site tile 24. A 24-unit icon at `n` points has strokes `n / 12` wide. The View button lost its 4-point gap: Lucide's chevron has its own space either side. A test rasterizes every icon at 48 pixels and checks it draws, and draws nothing on its box's edge (no clipped stroke).

#### Words that became icons, and glyphs that did

- **Saved state:** `Saved` draws nothing; `Edited` is a 6-point dot in `ink3` 8 points after the title, its middle at the middle of the title's lowercase letters (seen: within half a point at both scales); `Not saved` keeps its words. The dot is a round element, not an icon.
- **Cover:** `Change…` is the `image` icon with tip `Change cover` (a chip can now be an icon: `Item::chip_icon`).
- **View's steppers:** `Writing` and `Page` are their panes' icons (`toolbar::step_icon`), each with its name as its tip, under it (left of it is the window's edge, and right of it covered the value).
- **Found:** View's `−` and `+` and the New site tile's `+` were typed glyphs; they are Lucide's `minus` and `plus` now.
- **Menu rows:** none had an icon. The `✓` on a chosen row and the `›` on a row that opens another are type, not icons, and stay. David may want them as Lucide's `check` and `chevron-right`; that is his call.

#### Tips: Rune's `.help` could not center the cap

Measured on Xvfb in the drawer button's tip: Rune centers the name's line box and the cap's box on one line, and Instrument Sans's lowercase letters sit about 0.1 em below its line box's middle, so the cap's middle was 2 pixels above the letters' at 100% and 1 point above at 200%. `HelpLook` has no setting that moves one against the other. So, as the step says, the app draws its own tip everywhere (`app/src/tip.rs`):

- `tip::with` wraps a control in a row keyed `tip-at-<id>` that takes the control's size, with Rune's `hover_delays` (0.4 s in, none out). The pointer resting names the control's tip in `State::tips` (and `SettingsState::tips`); leaving clears it.
- `tip::layer`, drawn last in each window, draws it with Rune's `anchored` beside the wrapper, rounded to whole points: Rune places it on the side asked for, flips it when there is no room and keeps it inside the window, as `.help` did. The sides are sitting 10's (beside, wherever above or below would reach the page).
- Inside, the name's line is the cap's height (16 points) and the cap sits 1 point lower; the tip has 4 points over the first row and 5 under the last (6 with no cap). Measured: the cap's middle and the letters' middle both at 21.0 points, at 100% and at 200%, and the space above and below them equal.
- A press anywhere hides it (`on_any_press`), as `.help` did. A control that goes (the drawer closed by its key) takes its tip with it: Rune reports the hover ended. Tested.
- Every former `.help` is moved: toolbar (5), drawer (3), panel rows (pane and width icons, steppers, the stepper icons, the drafter row's tip, the cover chip), the status line's actions, the quiet line, Settings' icon buttons, and Sites (back, open folder, the New site tile). `toolbar::help_look` and `cx.help_look` are gone.

#### Numbers

| Metric | Budget | Sitting 10 | This step | Status |
|---|---|---|---|---|
| `cargo test` / `-- --ignored` / `bun test` | all pass | 296 / 10 of 10 / 343 | 298 (135 unit + 163 headless) / 10 of 10 / 343 | met |
| `cargo test`, wall | 30 s | 0.6 s | 1.4 s | met |
| `bun test`, wall | 30 s | 45.6 s | 45.4 s (`nvim.test.ts`) | not met, as before |
| One typed char at start / middle / end, CPU p95 | 0.4 ms | 0.209–0.274 / 0.320–0.499 / 0.180–0.218 | 0.279 / 0.318 / 0.184 | met |
| One typed char at 200% / on a `new:` line, CPU p95 | 0.4 ms | 0.311–0.443 / 0.304–0.313 | 0.324 / 0.315 | met |
| Drawer open with 500 posts, CPU p95 | recorded | 4.40 ms (earlier) | 5.13 ms | one run; the rows themselves have no wrapper |

The old tests that rasterized each file's icons (`toolbar`, `drawer`, `settings`) are folded into the one over every icon in `icons.rs`. `the_title_row_tracks_saved_and_edited_states` now asserts the mark comes and goes, not that two words differ.

#### What was seen on Xvfb, and what no one saw

The release app ran on private Xvfb displays (1400×900 points at `WINIT_X11_SCALE_FACTOR` and `GDK_SCALE` 1 and 2, Arch lavapipe), on a temp copy of `sites/app-slice` with temp `XDG_CONFIG_HOME` and `XDG_RUNTIME_DIR`, its process (the stub) and Hugo answering before the app; each run was stopped and checked gone. In Paper and in Ink, at 100% and 200%, every picture was looked at: the toolbar and each of its five tips; the edited dot; View with a pane's tip, the two-row zoom tip and the stepper icon's tip; the Post panel and the cover's tip; the drawer's top, `+`, a row's `···` and the gear with their tips; `Not saved` with Retry and its tip; Sites (back, folder, the `+` tile and a tile's `···`, with tips); Settings with the pencil's tip. No blur beyond antialiasing, no clipped stroke, nothing off center.

- **Found and fixed:** the stepper icon's tip, asked for at its left, flipped right over the `100%`; it is under the icon now.
- **The review's findings, fixed:** Settings' icon buttons returned their tip's wrapper, so each press handler, and the typing eye's 28-point height, landed on the wrapper: the eye sat 26 points tall at the top of its row and the labeled button had no press of its own. Each is now built whole, press included, then wrapped (`icon_button`, `typing_eye`); a test checks the eye's height and press, and the eye beside a key being typed was seen on Xvfb level with the field, Cancel and Save. The View button was wrapped only while View was closed, so opening it moved the button under a new parent; it is always wrapped now, and its tip is not drawn while View is open (`toolbar::tip_shown`). Left as they are, for David: the `✓` and `›` marks on menu rows, and no headless test of the cap's center line (it was measured in pictures).
- **Still unseen:** the eye and the bin beside a key the app keeps (the stub's process reads the repo's environment, so Settings shows `Set outside the app` with the pencil only; the eye beside a key being typed was seen); the Stop icon while drafting and Keep after a draft (no draft was run); Reload (a post changed on disk); a tip reached by the keyboard (`.help` showed none on focus either); a real HiDPI display and Hyprland; macOS.

### Before sitting 11: the server after the app closes (2026-11-29)

**What reproduced.** Nothing kept a server running past its idle wait.
- `test/site-process.test.ts` ("editors whose connections die uncleanly…") passed on unchanged code. It covers:
  - a socket destroyed mid-session;
  - one destroyed while the server sent it notes for 38 quick changes;
  - the starting bridge killed with SIGKILL.
- The release app on Xvfb, closed with Ctrl+W, SIGTERM or SIGKILL, closed after opening Settings, or started again inside the wait and closed: its server stopped after the idle wait every time.
- Only the app and its bridge hold the bridge's pipes.
- The site log never said when a process stopped, so it couldn't show which one lived an hour. The cause of the hour-long server is not known.

Two things were found and fixed:
- **For 100 ms after an editor's socket closed, a notice to every editor threw.** The server still counted that editor in those 100 ms, so its send threw (`Connection is closed`) and the editors after it missed the notice. Now an editor whose stream has ended is skipped, and a send that throws never stops the rest (`sendTo` in `src/server/main.ts`). The count and the idle timer are unchanged. The test ("a notice to every editor still reaches the rest…") failed 3 of 3 before the fix.
- **Closing the app said nothing to the server.** The server waited its idle minute, and an app started again inside it joined the old server, with that server's environment.

**Built.**
- **The site log** (`.rubric/logs/site.log`) has a line, each with the local time and how many editors are attached, when:
  - the process starts, with its pid;
  - an editor attaches;
  - an editor leaves (marked when it said `rubric/leave`);
  - the process stops.
  A test reads the stop line.
- **`shut` says `rubric/leave`** after the last save and `didClose`, before `shutdown` and `exit`. Every way the window closes runs `shut`: the close button, Ctrl+W and the window manager's close all reach Rune's `on_close`.
- **The app quits on SIGTERM, SIGINT and SIGHUP** as its close button does. Before, it handled no signal and died without saving or leaving. The handler only writes a byte to a pipe, and a thread waiting on it calls `AppHandle::quit`. The first signal resets the handler, so a second one ends the app at once. The bridge runs in a process group of its own, so Ctrl+C in the app's terminal reaches only the app, which leaves before closing the bridge. The review found this: in the terminal's group, the bridge died before the leave could be sent.
- **Settings' Jev key row** has no Change pencil while the server's key comes from the environment: a key saved there would not be the one in use.

**Measured, on Xvfb** (release build, a temp copy of `sites/app-slice`, a 60 s idle wait, so only the leave could stop it in time). From the close to the server and Hugo being gone:

| How the app closed | ms |
|---|---|
| Ctrl+W | 28 |
| close button | 105 |
| window manager's close (`WM_DELETE_WINDOW` sent directly by a small Xlib program; Xvfb has no window manager) | 23 |
| SIGTERM | 22 |
| SIGINT | 22 |
| SIGHUP | 22 |
| SIGINT to the app's whole process group, as Ctrl+C sends it | 45 |

A word typed and followed at once by SIGTERM was in the file. The ignored test `closing_the_app_stops_its_sites_process_and_hugo_unless_another_editor_is_on_it` checks the 1 s, and that a second editor keeps the process.

**Not seen.**
- The hour-long server's cause.
- Hyprland's own close and a session logout (rows Q3 and Q4 in `testing/TESTING.md`).
- Neovim beside the app (Q5).
- The `Connection is disposed` line still logged as an editor leaves. It comes from a request answered after its editor left, and does no harm.
- The Mac build of the signal handler (`libc::pipe`, `sigaction`), which was not compiled here.

### Sitting 11, step 0: a tip level with its control, and models while a tool is chosen (2026-11-29)

**Why Keep's tip sat high.** Rune keeps every anchored overlay 8 points inside the window (`MARGIN` in Rune's `runtime/anchor.rs`). It has no setting for that.
- The status line's tick is centered 17 points above the window's bottom.
- A 26-point tip centered on it would end 4 points from the edge.
- So Rune moved it up 4 points: the tip's middle was at 679, the tick's at 683, in a 700-point window.

The toolbar's tips sit just clear of the top margin, and the drawer's gear is 23 points from the bottom. Any control within 8 points plus half a tip of the top or bottom edge was moved off its line the same way.

**The fix** (`app/src/tip.rs`).
- **A tip beside its control:** Rune places an element with no height there, and the tip hangs centered from it.
  - The element is one point tall when the tip's height is odd (`height()`), so the tip stays on whole points.
  - The margin can only move a tip whose control's middle is within 8 points of the edge, and none is.
- **A tip above or below its control:** Rune places it as before, kept inside the window. Settings' close tip needs this, being near the window's right edge.

**The test** (`a_tip_beside_its_control_is_level_with_it_in_the_toolbar_drawer_a_panel_and_the_status_line`) checks that each tip's middle is its control's middle, on whole points:
- the status line's Keep;
- the toolbar's drawer button and gear;
- View's stepper (under it, two rows);
- the drawer's `+` and gear;
- the menu's Draft row;
- a two-row tip beside the toolbar's gear, whose height is odd, with `height()` checked against the laid-out height.

It fails on the old `tip.rs` (679 against 683).

**Seen on Xvfb**, release build, Paper and Ink. Each tip was level with its control:
- the status line's `Draft` and Keep (tick);
- the toolbar's drawer button and gear;
- the drawer's `+` and gear;
- the menu's `Test` beside Draft and Reroll.

**Models while a tool is chosen.**
- **What went wrong:** the server's `rubric/drafter` answer names the server's own drafter, not the tool asked about. The app kept one model list and replaced it only when the answer came, so the last tool's models stayed, and could be pressed, under the new tool. In the Draft menu's drafter panel, choosing a tool cleared the offer, and the panel was then not drawn again until the answer.
- **One store of each tool's models** (`tool_models` on `State`), filled by every answer for the tool that was asked about. Both Settings and the drafter panel read it.
- **Settings:**
  - Choosing a tool shows its stored models at once, or one quiet `Loading` row and no model rows.
  - Settings asks for every other installed tool's models when it opens (after `rubric/harnesses`). Each answer is passed on to the Settings window, which keeps its own copy. The review found that at first they were passed on only for the chosen tool, so choosing another one showed `Loading` for the whole round trip.
  - A site switch drops those requests, so a request id can't catch the new server's answer.
- **The drafter panel:**
  - It drops an answer to an earlier request (`offer_for`).
  - It draws the tool's stored models or `Loading` at once.
  - It shows Effort only with the offer for the chosen tool.
- **Tests:** two cover pressing where the old model's row was before the answer comes, in Settings and in the drafter panel. The Settings drafter test also checks the request as Settings opens, and that the list is empty and loading in between.

**Not seen:**
- The `Loading` row in a picture: on Xvfb both tools' models had arrived before the tool was chosen. Only the tests cover it.
- The drafter panel with its tool changed, on screen.
- Under OpenCode, Settings showed no effort chosen. That was there before, and was not changed.

### Before sitting 11: what David saw on 2026-11-29 (motion, fields, the model list, a press outside)

Built on `shell-3`, in `app/` only. Every check used the stub and a temp copy of `sites/app-slice` on a private Xvfb with lavapipe and a temp config folder. Frames were grabbed at 66 a second (about 15 ms apart) with `ffmpeg -f x11grab`, and consecutive frames were compared with `magick compare`.

**1. A menu appears whole.**
- **Cause:** two kinds of motion.
  - `opening()` faded each panel in and scaled it from 0.98.
  - Rune gives every element without a transition a 0.3 s fade in and a 0.24 s fade out. That covered the draft line's edge and label, tips, the drawer's menus and forms, and rows that change.
  - Headless, on the old code, a line's menu drew its first frame at opacity 0.2 and 98% size, and the draft marks at opacity 0.3.
- **Fix:**
  - Each window's root lands every change at once (`at_once` in `lib.rs`: `instant_changes`). `opening()` is gone.
  - Only the drawer and the panes keep their motion (`animated_changes`): the drawer's slide, and the panes during a change of view. What the drawer holds still lands at once.
- **Tests:**
  - `every_menu_is_drawn_whole_in_the_frame_that_opens_it_and_gone_in_the_frame_that_closes_it` covers View, a line's menu, the drafter's panel, a post's menu and the site's form.
  - `a_tip_is_drawn_whole_in_the_frame_it_shows`.
  - Both compare every element's place, opacity, scale and colors between the first frame, the third and the still one. Both fail on the old code.
- **A test that only passed because of the spring:** `drawer_post_menu_stays_inside_drawer_for_first_and_last_row` read the menu mid-move. The row it injected is laid out again at 971 pt, outside the drawer, in the same frame. It now uses the lowest row the drawer shows.
- **Seen on Xvfb:** View, a line's menu, the drafter's panel, a post's menu, the site's form and Settings each change in one frame, with nothing after it; each closing is one frame too. The drawer still slides over 10 frames.
- **Not fixed:**
  - When a menu closes with the pointer resting on a control, that control's hover comes back one frame later (View's button, the drawer's row, the site's name). The scrim held the hover, and Rune hands it back a frame after the scrim goes. It is one step, not an ease.
  - In Settings, the model list's scroll bar (rune_kit's, shown on a scroll) fades in and out. That is the kit's indicator, and it was left alone.
- **Cost:** a menu's opening frame is drawn whole now. On the typing bench, `menu_open` went from 0.48 to 0.62 ms and `part_menu_open` from 0.54 to 0.84 ms (medians). The cost is `instant_changes` on the root, measured by taking it out.

**2. A text field never changes its row's height, and has no colored outline.**
- **Hairlines:** every field has a 1-point hairline:
  - the key's and the folder's in Settings;
  - the site's form;
  - a panel's field (post details, Insert part…);
  - the drawer's rename;
  - Sites' Name, Kept in and the folder field.
  - No accent border or ring remains on a field, focused or not, and the folder field's error is its line of text alone.
- **Heights:**
  - The key's and the folder's fields, their eye, Cancel and Save are 26 points, the height of the row they replace (`ROW` in `settings.rs`).
  - Sites' Kept in field is 34 points, like its box.
  - The drawer's rename draws its hairline as an outline 3 points outside the title, so the row keeps its height and the words stay put.
- **Other accents:** View's keyboard row is shaded, as a menu's row is, and the Remove step's Keep has a hairline. The accent rings left are focus rings on buttons, rows and Sites' open tile.
- **Tests:**
  - `opening_the_keys_field_leaves_every_row_where_it_was_and_no_field_has_a_colored_outline`.
  - `renaming_a_post_in_the_drawer_keeps_its_row_and_words_in_place`.
  - Both fail on the old code.
- **Seen on Xvfb:** opening the key's field changed 0 pixels in the rows under it, and the drawer's rename changed 0 pixels in the rows below it.

**3. The Model list changes once.**
- **Captured with the code before this section,** with both tools' models already kept, for 2 s after each press:
  - **Settings:** one changed frame per switch, both ways, four times. With the stub, the answer came within that frame.
  - **The drafter's panel, OpenCode to Claude Code:**
    - Frame 16: the panel jumps, still holding OpenCode's list.
    - Frame 17: the panel is at its new size, still with OpenCode's list and tick.
    - Frames 19 to 35: Claude Code's names fade in over OpenCode's in the same rows, and the ticks cross-fade.
    - Frames 19 to 56: the panel eases to its new place.
    - Frame 63 (about 0.7 s, when the answer came): the same list is drawn again.
  - **The drafter's panel, back to OpenCode:** the panel grows over about 40 frames, and the list is drawn again at frame 63.
  - **With step 1 alone:** the list landed in two steps. Frame 16 had Claude Code's models with no tick and no Effort row. Frame 17 added both.
- **The causes, against the plan's list:**
  - **The list was set twice: confirmed, in both places.**
    - Choosing a tool cleared the offer. The panel was drawn from the kept models without the tick or the efforts, and the answer then added them.
    - Settings set no model and kept the last tool's efforts until the answer.
  - **The rows' change was eased: confirmed.**
    - Settings keyed rows by position (`settings-model-{idx}`).
    - The drafter's panel keyed them by name, but every row faded out and in by default.
  - **`reveal_model`:** Settings scrolled with the answer, not at the press. Now it scrolls in the same handler as the press.
  - **The tick moving:** it is the tick arriving with the answer (cause 1). It never moved to another model.
- **Fix:**
  - `draft::Kept` holds each tool's models, its efforts asked with no model, and its suggested model, filled from every answer.
  - Choosing a kept tool draws its whole list at the press:
    - the drafter's panel builds the offer from it;
    - Settings picks the model and effort the answer would pick (`Kept::pick`, also used where the answer is applied).
  - Settings' rows are keyed by tool and model (`settings::model_key`).
  - An answer that changes nothing draws nothing: `incoming` returns false when no panel changed, and `apply_snapshot` answers whether anything drawn changed (`update_if`).
- **Tests:**
  - `a_tool_chosen_again_in_the_drafters_panel_draws_its_list_whole_and_its_answer_draws_nothing`.
  - `a_tool_chosen_again_in_settings_draws_its_list_whole_ticked_in_view_and_the_answer_draws_nothing`.
  - Each fails with its fix taken out.
- **Seen on Xvfb after the fix:** one changed frame per switch, both ways, four times each, in Settings and in the drafter's panel. The frame has the tick and the Effort row, and nothing changes in the 2 s after.

**4. A press outside closes it.**
- **What a press outside did before, and does now:**

| Open | Before | Now |
|---|---|---|
| Settings | The press acted in the main window (caret, buttons, the page's links), and Settings stayed open | Settings closes, as its Esc does: a key half typed is dropped. Nothing else happens, and the writing keeps the keys. In the page too |
| A line's menu (a `new:` line's, a part's, Insert part…, the words menu, the themes list) | On another line, the caret moved there and the menu closed because the caret left. On the toolbar, the button acted, opening the drawer for instance. A right-click on another line opened that line's menu. In the page, the press reached the page and the menu stayed | Closes as Esc does, top panel first (a take shown goes back), and the press goes no further. The wheel still scrolls the writing |
| A second panel (the drafter's, takes, notes, similar parts) | As a line's menu | Both close; nothing is sent |
| View | Closed, and nothing else in the app. In the page, it closed, but the press reached the page (a link was followed) | As before in the app. In the page, the press is swallowed |
| Post details | As View | As View |
| A post's menu, and its Delete step | In the drawer: closed. Outside the drawer, below the toolbar: closed with the drawer. On the toolbar: the button acted. In the page: closed with the drawer, and the press reached the page | On the toolbar: closes with the drawer, and the button does nothing. In the page: the press is swallowed. In the drawer and below the toolbar: as before |
| The site's form | As a post's menu | As a post's menu |
| Sites' new-site sheet and a tile's menu | Closed, nothing else (full-window scrims). The page is hidden on Sites | Unchanged |
| The date's picker | Not built yet | Not built yet |
| The drawer itself (not in the list) | Below the toolbar: closed. On the toolbar: the button acted. In the page: closed, and the press reached the page | Unchanged |

- **How the page swallows a press:**
  - The web view is a native window over the app, so Rune's scrims do not cover it.
  - After each frame the app sets a shared flag while something is open (`state::covered`).
  - The web view's `button-press-event` then stops the press, and its release, before WebKit, and calls `state::page_pressed_covered`.
  - Closing is never tied to losing focus.
- **Wiring Settings:**
  - Settings tells the main window when it closes (`on_hidden`).
  - The main window closes Settings through `on_close_settings`.
  - Its scrim keeps the focus where it was (`preserve_focus_on_press`).
- **Tests:** one for each row, `a_press_outside_…` and `a_press_in_…`.
  - The four for a line's menu, a second panel, a post's menu and the site's form fail on the old code.
  - View, post details, the Delete step and Sites already closed in the app, and their tests guard that.
  - `right_click_with_a_panel_open_on_another_line_…` now expects the first right-click to close the menu and the next to open the pressed line's.
  - `the_gears_open_settings_from_the_drawer_and_the_toolbar` closes Settings before pressing the second gear.
  - The key's eye is checked against the field's height, not 28.
- **Seen on Xvfb:**
  - With Settings open, a press on the writing closed it, and the next press placed the caret.
  - A press on the page clear of Settings closed it.
  - With a line's menu open, a press on the page's RSS link closed the menu, and the page loaded nothing. With nothing open, the same press loaded `index.xml`.
  - With View open, a press on the link closed View, and nothing loaded.

**The review's fixes:**
- **Settings opened from Sites** now has its scrim there too. A press on a tile closes Settings and opens no site.
- **The wheel over the Settings scrim** still scrolls the writing.
- **A sync that only hides the key** draws: `drawn()` now includes `key_revealed`, the theme's name and whether it follows the system (`a_sync_that_hides_the_key_draws_it_hidden`).
- **A page press that closes something** asks for its slide with `tx.animated()`.
- **The slide on a page press, on Xvfb:**
  - With the drawer open alone, a press in the page closes it in one frame on the code before this section too. Esc, or a press in the writing, slides it over 9 frames.
  - With a post's menu open, a page press also closes it in one frame, so `tx.animated()` does not bring the slide back.
  - This was already so, and it is left as found.

**Not seen running:**
- Ink on Xvfb: only Paper was captured.
- Presses outside a post's menu, the Delete step, the site's form, post details and Sites on Xvfb: only headless.
- Focus following the pointer on Hyprland (S12).
- The folder field in Settings, which needs the portal to be absent.
- HiDPI.
- The `Loading` row.

### Sitting 11, steps 0b, 1 and 3: no colored rings, the key's buttons, the date's picker, a stepper's end (2026-11-29)

Built on `shell-3`, in `app/` only. Step 2, the Draft band, is not built: where it costs least is below, for David to decide.

**Step 0b.**
- **Rings.** The drawer's site name, gear and the row the keys are on are shaded with `hover`, as a hovered row is; the open post stays weight alone. In Sites the tile with the keys has a 1-point ink line on a ring 3 points outside the card (`sites::ring`, negative margins, so nothing moves), and the open site has Lucide's `check` after its name. A hairline on the card itself was tried first: in Ink, light ink on the site's light card could not be seen.
- **Search of `app/src` for the accent on a border, outline or ring:** none left. The one other `outline` is the drawer's rename field, in the hairline color. The app sets no Rune `focus_ring`. The accent remains as fills (Save, a chosen day) and the caret.
- **The key's buttons.** `Save key` reads `Save`, and is unlit (`hover`, `ink3`, as the design's `BTNS`) and takes no press while the field is empty; `Remove key` in the Remove step reads `Remove`. Field, Cancel and Save are each 26 points tall (`ROW`), lit and unlit (a test measures all three in both states). Pressing the dimmed Save no longer takes the caret out of the field (`preserve_focus_on_press`).
- **The Draft row's tip** is gone, with `Item::tip` and `tip::with_full`. `Named::tip` is left for sitting 12, which replaces the row's note.

**Step 1, the date's picker** (`calendar.rs`; `post::toggle_picker`, `picker_key`, `pick_day`, `sync_warning`; drawn by `date_picker_view` and `date_end` in `lib.rs`).
- The Date field ends with Lucide's `calendar` (tip `Choose a date`, `Alt+Down`). A month opens under the field, as wide as it, six weeks always so it keeps its height; over it when the pane has no room below. The post's day is filled with the accent; the day the keys or the pointer are on is shaded. `‹` and `›` (Lucide `chevron-left`, `chevron-right`, tips with `Page Up` and `Page Down`).
- Keys while it is open: the arrows move a day and a week, across months and years; Page Up and Page Down a month; Return writes the day; Esc closes the month alone. Any other key closes it and goes on.
- A press outside the month closes it alone and goes no further: its own scrim in the window, and `pressed_outside` for a press in the page.
- The week's first day: `nl_langinfo_l` on a locale of the writer's `LC_TIME` alone (`newlocale`, so the global locale is untouched), items 102 (`week_1stday`) and 104 (`first_weekday`), which the libc crate does not name; their values were read from glibc's header. Sunday when either cannot be read, and off glibc.
- A date typed another way shows how it reads at the field's right (`6/20/2026` shows `20 June`). Text left or submitted that cannot be read is red, with `Not a date` and one fix, `Use <today>`, under it (`Row::Warn`, a row the keys reach). The warning goes while the field is typed in, and comes back on Return or leaving. A post whose date on disk cannot be read opens with it.
- Not built from the design: its red field border (the no-colored-border rule; the text is red instead) and its `None` placeholder (sitting 9's `12 June 2026` stays).

**Step 3.** A stepper's `−` or `+` at its end stays where it is, transparent with a 1-point hairline in `line` and its icon in `ink3`, and takes no press (as before).

**Step 2, where the Draft band costs least (not built).**
- **(c) In the catalog's `layouts/baseof.html`, inside `<body>`, behind `hugo.IsServer` (recommended).** One `{{ if .Draft }}` element. Nothing runs per keystroke beyond the rebuild that already happens, and `rubric-live.js` morphs `<body>` after each rebuild, so the band comes and goes with the Draft switch without a reload. It cannot go in `<head>`: a head change makes the page reload (`rubric-live.js:161`). Never in a built site, three ways: `hugo.IsServer` is false under `rubric build`, the build passes no `--buildDrafts` so a draft page is not rendered at all, and `testing/TESTING-full.md:446` checks `public/` for the live layer. The cost: it shows in every live preview, Neovim's and a browser's included, not only in the app's page; and it is in the universal catalog's template, so the other catalogs (`blog`, `slice`) do not show it.
- **(b) The app injects it into its web view** (`evaluate_script`, none in the app today). App-only and safe from builds by construction, but new plumbing to the web view's thread, redone after every page load, and placed outside `<body>` or the morph removes it.
- **(a) A relay message from the server to `rubric-live.js`.** A new broadcast on each change and new script to draw it; no gain over (c).

**Seen on Xvfb** (release build, a temp copy of `sites/app-slice` with temp `XDG_CONFIG_HOME` and `XDG_RUNTIME_DIR`, the stub, Paper and Ink at 100%; keys reach the window only after `xdotool windowfocus` on the window named `Rubric`): the Date field's end, the month (Sunday first on this en_US system), the keys' day moving into December, `Esc` closing the month alone, `20 June` beside `6/20/2026`, `Not a date` with `Use 29 November`, View's `−` at 80% outlined and dimmed, the drawer's keyed row shaded with the open post bold, Sites' ring on the open tile and on `+`, and the check after the open site's name. Every run was stopped and checked gone.

**Not seen running:** HiDPI; a Monday-first locale (only the unit test of glibc's two items); the month opening over the field at the pane's foot; Settings' key buttons on Xvfb (only measured headless: 26, 26, 26 points); the fix row reached by the keys.

**Measured.** `cargo test` 330 (138 unit + 192 headless) in under 2 s; `cargo test -- --ignored` 11 of 11; `bun test` 345 pass in 49.5 s (over 30 s, `test/nvim.test.ts`, as before); the typecheck passes. Typing, release, p95: start 0.211 ms, middle 0.317 ms, end 0.186 ms, at 200% 0.308 ms, on a `new:` line 0.308 ms, all under 0.4 ms.

### Sitting 11, step 2: the Draft strip above the page (2026-11-29)

Built on `shell-3`, in `app/` only, as decided in the plan: the app draws the strip; nothing in any catalog changed.

- **One element.** `band::view(label, width, palette)` in `app/src/band.rs`: the text in the caption font (12, weight 500) in `ink2`, on `ground`, a 1-point `line` hairline under it, 28 points tall with the hairline (the design's `padding: 6px`, `12px/1.3` and border), the text inset 7% of the pane's width as the design's band is. The theme picker passes `Sample`. `band::label` says `Draft` when the app's front matter says `draft: true`.
- **The page gives way.** `state::page_sheet` takes the strip's height off the pane's top (`band::below`), so every path that places the web view (a layout, View's zoom and widths, the view and drawer slides) puts it under the strip; `page_presented` reads the page's y under the strip too, or a slide in both-panes Desktop 100% never came to rest. The sheet's side lines (`page-frame`) start under it. The strip is a child of the `page` element, so it slides with the page and keeps the pane's width and its own size at every zoom and width.
- **In the frame it is pressed.** When the strip comes or goes (`band_synced` differs), a zero-size element mounts and its `on_mount` (`state::band_changed`) gives the web view its new bounds before that frame is painted (as `writing-zoom-*` does for the writing). A slide running then was aimed with the strip as it was, so it ends there and the view lands at once (the review's find: otherwise it never came to rest). In a pane shorter than the strip and a point, the page keeps the whole pane, so the web view is never 0 high.
- **Tests** (headless): a draft has the strip across the pane's top and the web view 28 points lower and shorter, a published post neither; the Draft row pressed shows the strip and moves the web view in that frame, and pressed again takes both back; in page-only view the slide comes to rest under the strip, and in Phone width the sheet's frame starts under it. Draft pressed while the panes slide, the slide still comes to rest under the strip. Each fails with its piece taken out. The drawer's page-only test opens a draft, so its bounds are now under the strip.

**Seen on Xvfb** (release build, a temp copy of `sites/app-slice` with temp `XDG_CONFIG_HOME` and `XDG_RUNTIME_DIR`, the stub, 1400 by 900): in Paper and Ink, in both panes and page-only view, Desktop and Phone width, at Fit and 100%, the strip spans the page pane at one size with the page under it. The Draft row pressed: the strip is there 50 ms after the press, and goes the same way. No reload: the app's log has the same two `page loaded` lines (home, then the post) before and after every press. A second or so later the server's rebuild scrolls the page to the caret's line, as any change does. Mid-slide (`Ctrl+3`, `Ctrl+1`) the strip moves with the page at its width. Every run was stopped and checked gone.

**Not seen running:** HiDPI; a single frame captured at the press (only the 50 ms picture, and the headless test); the Draft switch pressed in page-only view, where post details cannot open; a page crash with the strip showing; `Sample`, since the theme picker is not built.

**Measured.** `cargo test` 334 (138 unit + 196 headless); `cargo test -- --ignored` 11 of 11; the typecheck passes. Typing, release, p95: start 0.243 ms, middle 0.325 ms, end 0.194 ms, at 200% 0.329 ms, on a `new:` line 0.348 ms, all under 0.4 ms.

### Sitting 12: the drafter's chooser (2026-11-29)

Built on `shell-3` as planned ("The fourth round, reviewed, and sitting 12: the drafter"); the decisions the plan left open are in its "Decisions the build made (sitting 12)".

- **The server (step 1).** It already named each tool and whether it is installed (`rubric/harnesses`), a tool's models and one model's efforts (`rubric/drafter`). Added: efforts least first, every listed model's steps in one answer (`steps`), and the drafter in parts (`drafterNote`, `note`). Tests in `test/harness.test.ts` and `test/drafts.test.ts`, and at the request level against the stub in `app/tests/server.rs`.
- **One element.** `app/src/chooser.rs`: `Chooser` is plain data with its keys; `view` is generic over the window's state through `chooser::Owner`, which `State` (`draft.rs`) and `SettingsState` (`settings.rs`) implement. At the caret it is a panel with no rows (`Panel::chooser`) placed as a first panel (under its line, or above it when there is no room) under a row back to the menu.
- **The marks.** `app/src/marks.rs` compiles the eleven files of `app/marks/` in, each wrapped in a group of the text's color; all eleven are one flat shape and draw.
- **Found in review and fixed:** a model chosen with no effort set took its lowest step, which for OpenAI's models is `none`; Settings opened with the keys on the first tool, so two tools were shaded and `Return` switched the drafter; `Left` on the tools closed the chooser and moved the caret; closing the chooser while its filter had the keys swallowed the first letter typed after it reopened. Each has a test.

**Seen on Xvfb** (release build, a private Xvfb, a temp copy of `sites/app-slice` with a post holding a `::: new:` line at its top and one at its foot, temp `XDG_CONFIG_HOME` and `XDG_RUNTIME_DIR`, no portal, the stub; OpenCode's models listed by the real `opencode`, which costs nothing): in Paper, the Draft row with the stand-in's flask and `Test`; the chooser on Claude Code's four models, Sonnet chosen and the effort stepped to `high` with the keys, three of five bars on the row after `Esc`; OpenCode `Loading` and then its 31 models with the filter and the chosen model in view; a filter typed (`luna`, four matches, the first shaded) and one matching nothing (`No match`); `opencode/big-pickle`, a model with no effort, with no bars in the chooser or on the row (`big-pickle`); the chooser opening upward above the line at the window's foot; Settings with the same chooser in its one size, OpenCode chosen and a filter typed there. In Ink, the chooser at `high`, the row and Settings. At 860 points wide, the tools as a row of marks above the models, inside the pane. Every run was stopped and checked gone.

**Not seen running:** the real server's Draft row (the stub's is always `Test`); HiDPI; the Mac; a tool not installed (both are installed here; the headless tests cover it); Codex, Antigravity and Pi, which the server does not name yet; the motion frame by frame (the chooser is drawn whole in its first frame by `at_once`, and nothing in it has a transition).

**Measured.** `cargo test` 380 (172 unit, 208 headless); `cargo test -- --ignored` 12 of 12; `bun test` 358 pass (50 s, over the 30 s rule because of `test/nvim.test.ts`, as before); the typecheck passes. Typing, release, p95: start 0.22 ms, middle 0.32 ms, at 200% 0.32 ms, on a `new:` line 0.32 ms; a menu's answer to frame 0.63 ms median, a part's menu 0.74 ms, as before.

### Sitting 13: looking is not choosing, the Draft row's note, no key caps (2026-11-29)

Built on `shell-3` as planned ("Sitting 13"); what the plan left open is in its "Decisions the build made (sitting 13)". No server change was needed.

- **Key caps.** No row in any menu or popover draws a key (`item_view` and the status line in `lib.rs`); every key still acts, and keys stay in tips.
- **The Draft row's note.** The mark, the whole model, the bars, then Lucide `sliders-horizontal` (`icons.rs`, from `lucide-static` 1.84.0). A panel holding a note is as wide as its row needs, up to the chooser's 432 points (`Panel::drawn_width`, `Note::width`, measured with `draft::ui_width`).
- **Looking is not choosing.** `Chooser` holds the tool chosen (`tool`) and the tool shown (`shown`); a press on a tool, or the keys moving to it, only shows its models. At the caret the line's choice and the Draft row stay as they are; in Settings nothing is saved or sent (`SettingsState::shown`, and `on_tool_models` asks the main window for a tool's models without choosing it). A model pressed in the tool shown chooses tool, model and the nearest effort at once. Settings' old path that chose a tool's model when the tool was pressed (`auto_apply`) is gone.
- **The review's faults.** (a) Falls out of the above: a tool look never drops the effort, and a model whose steps come later takes its nearest step when they come. (b) The chooser shows the line's own choice as it is, never the default's effort under it. (c) `model_hover` and `settings::model_key` removed; `pick_model`'s comment says what it does.
- **Found while running it, fixed:** at the caret, a tool whose models came after the press stayed scrolled to the top instead of its starting model (the reveal had come from the old automatic choice). The answer now reveals it; `a_typed_filter_narrows_the_models_that_can_be_pressed` checks it, an addition to an existing test, since the old code revealed it through the choice it made.

- **Found in review, fixed:** in Settings a tool looked at whose listing failed showed `Loading` for good, with its reason lost (the look goes through `tool_models_reqs`, which kept nothing for an answer with an error); the reason is now kept per tool (`tool_errors`) and shown in the models' place. A tool looked at whose list came after the press now has its starting model in view in Settings too. The 5a test now holds `xhigh` on a model that stops at `high`, with the answer naming the same default, so it can tell the held effort was used. Not settled: whether a `rubric/drafter` answer can carry the drafter from before a `rubric/setDrafter` sent just ahead of it (the old code had the same exposure).

**New tests, each failing on the code before this sitting** (run against `cd516f9` with only the helpers they name added: `Chooser::shown`, `draft::ui_width`, the row's name key): `a_tool_looked_at_at_the_caret_chooses_nothing_and_the_chooser_opens_again_on_the_chosen_tool` (the press chose OpenCode for the line), `a_model_pressed_in_a_tool_looked_at_chooses_tool_model_and_the_nearest_effort_and_is_where_its_keys_start` (effort `None`, not `high`), `the_chooser_shows_the_lines_own_choice_and_never_the_defaults_effort_under_it` (`low`, not none), `each_bar_takes_a_press_across_sixteen_points_and_the_rows_height` (7 by 22), `a_long_model_name_is_whole_on_the_draft_row` (52 of 156 points shown), `in_settings_a_tool_looked_at_sends_and_saves_nothing_and_a_model_there_chooses_both` (the press asked the main window to choose OpenCode). `in_settings_a_tool_looked_at_whose_models_fail_shows_why_not_loading` guards the review's find; the old code had no such fault, so it fails only without the fix (checked). The unit test `a_tool_looked_at_ticks_nothing_and_draws_no_meter_and_its_keys_start_on_its_first` is on the new fields and does not compile on the old code. Seven sitting 12 tests that asserted a tool press chooses were rewritten to the new rule.

**Seen on Xvfb** (release build, a private Xvfb, a temp copy of `sites/app-slice` with a post holding a `::: new:` line, temp `XDG_CONFIG_HOME` and `XDG_RUNTIME_DIR`, the stub; OpenCode's models listed by the real `opencode`, which costs nothing), in Paper and Ink: the menu with no key cap and the sliders after `Test`; the chooser looking at OpenCode while Claude Code is chosen, Claude Code keeping its check, OpenCode shaded, nothing ticked, no meter, the list on OpenCode's starting model; `opencode/nemotron-3.5-lightning-free` chosen and the Draft row showing `nemotron-3.5-lightning-free` whole in a widened menu; at 860 points wide, the row of marks with Claude Code's in ink and OpenCode's gray and shaded; Settings looking at OpenCode with Claude Code checked and `app.json` holding only the theme. Pictures, kept outside the repo: `/tmp/claude-1000/-home-david-Projects-github-rubric/6088df64-e863-4696-974b-e90d05549938/scratchpad/shots/paper-menu-long.png`, `/tmp/claude-1000/-home-david-Projects-github-rubric/6088df64-e863-4696-974b-e90d05549938/scratchpad/shots/ink-menu-long.png`, `/tmp/claude-1000/-home-david-Projects-github-rubric/6088df64-e863-4696-974b-e90d05549938/scratchpad/shots/paper-looking-wide.png`, `/tmp/claude-1000/-home-david-Projects-github-rubric/6088df64-e863-4696-974b-e90d05549938/scratchpad/shots/ink-looking-wide.png`, `/tmp/claude-1000/-home-david-Projects-github-rubric/6088df64-e863-4696-974b-e90d05549938/scratchpad/shots/paper-looking-narrow.png`, `/tmp/claude-1000/-home-david-Projects-github-rubric/6088df64-e863-4696-974b-e90d05549938/scratchpad/shots/ink-looking-narrow.png`, `/tmp/claude-1000/-home-david-Projects-github-rubric/6088df64-e863-4696-974b-e90d05549938/scratchpad/shots/paper-settings-looking.png`, `/tmp/claude-1000/-home-david-Projects-github-rubric/6088df64-e863-4696-974b-e90d05549938/scratchpad/shots/ink-settings-looking.png`. Every run was stopped and checked gone.

**Not seen running:** the real server's Draft row with bars for a long model (the long model seen has no effort steps); a choice at the caret against a real draft; HiDPI; the Mac; the status line's warning fix without its cap (headless only).

**Measured.** `cargo test` 388 (173 unit, 215 headless), 1.4 s; `cargo test -- --ignored` 12 of 12; `bun test` 358 pass in 49.75 s (over the 30 s rule because of `test/nvim.test.ts`, as before); the typecheck passes. Typing, release, p95: start 0.26 ms, end 0.22 ms, at 200% 0.44 ms (0.49 ms on an earlier run), on a `new:` line 0.33 ms; a menu's answer to frame 0.53 ms median, a part's menu 0.67 ms.

### Sitting 14: the page pulled back, as a scaled frame (2026-11-29)

Built on `shell-3` as planned ("The page view: sittings 14 and 15"), commits `a98d277` and `d1aae74`. The builder's report was lost (its session was stopped by a safeguard after the build), so this is from the diff, its pictures and David's try.

- **The frame.** The web view always holds a small page of the app's own (`page::frame_html`, loaded at the site's origin so its script reaches the frame's scroll) with the site's page in one frame. Under 100%, and for Phone at any step, the frame is the page's real width (1200 or 390) scaled with `transform` (`PageCmd::Frame`, `state::frame_scale`); at 100% and over on Desktop it fills the view and `WebView::zoom` is used as before. The frame page draws the ground and the sheet's hairlines (`PageCmd::Colors`), waits for the server before loading, and says each page its frame loads (`loaded: <url>` over wry's IPC, in place of the main frame's load event).
- **Steps:** 25%, 33%, 50%, Fit, 100%, 125%, 150%; `Fit` has no 50% floor. **Ctrl+scroll** over the page moves between 25% and 100% around the pointer (`state::page_wheel_zoom`, `page_free`, never kept); the stepper names the nearest step.
- **The page's scale.** David's `Fit` was pushed right: his session has `GDK_SCALE=2` with both monitors at scale 1, so the web view drew two device pixels to a CSS pixel while Rune drew one to a point, and the page had always been twice its size there. The page's GDK display now takes the app window's whole scale (`gdk_x11_display_set_window_scale` through `gdkx11`, `page::gdk_window_scale`), so a CSS pixel is a point whatever `GDK_SCALE` says. Pictures at `GDK_SCALE=2` and `1` are the same pixel for pixel at `Fit` and 50%.
- **Seen:** on a private Xvfb, `long.md` at `Fit`, 33% and 25%, and a 12 px caption at `Fit` breaking its lines as a browser 1200 wide does. David, natively: every step, scrolling, and after the scale fix `Fit`.
- **Not seen or not known:** the builder's step 1 answers (the crash restart through the frame, the theme picker's `Sample`, its scroll timings at 33%); Ctrl+scroll's anchor and a press in the page at `GDK_SCALE=2`; a fractional window scale, where the page draws at the whole number under it (so before too); the Mac.
- **Measured.** `cargo test` 393 (175 unit, 218 headless).

### Sitting 15: a click in the page moves the writing there (2026-11-29)

Built on `shell-3` as planned, commit `82b08d9`.

- **The page** (`rubric-live.js`): a plain left click finds the block's line from the nearest `link[data-rubric-line]` among the block's own siblings (a click between blocks is the block above) and posts it to the relay (`POST /click`). Nothing is sent for a click on a link, a button, a form control, media or anything with a pressing role, with a modifier, as a double click, after a drag of more than 4 px, at the end of a selection, or in the site's header and footer. The cursor that comes back for the writer's own click moves the page only if its block is out of view.
- **The server:** `relay.onClick` to `SiteServer.click`, which sends `rubric/clicked` (`uri`, `line`) to the editors with that post open (`Workspace.fileOf`). Dropped: a line past the end, a page no editor has open, and a page drawn from another count of lines than the editor's text (`CursorHold.drawn`).
- **The app** (`state::page_clicked`): panels close, the caret goes to the line's start, the keys come back from the page, and the writing scrolls a third of the way down to the line only when it is out of view (`reveal_caret`). The text and the saved state are untouched; a line in the front matter or past the end does nothing.
- **Decided in the build:** the catalog's version is not bumped (Jev does not read the script). Neovim does not follow a click (a few lines in `editors/nvim/`, not built). Inside a part that holds other parts the click goes to the outer part's line, the only one marked.
- **Not caught:** a click on a page behind the text whose count of lines happens to match.
- **Seen** (the builder, a private Xvfb at `Fit`, the stub): a click on a paragraph, typing after it, a click after scrolling the page, Ctrl+click and a drag sending nothing, a click between blocks. David tried it natively. **Not seen:** other steps and Phone, a click with a menu open, parts with their own scripts, Neovim.
- **Measured.** `cargo test` 397 (175 unit, 222 headless); ignored 13 of 13; `bun test` 363 pass in 50.7 s; typing p95 start 0.25 ms, at 200% 0.46 ms, a menu 0.57 ms median.

### Sitting 17: the motion and the behavior, the shell's last (2026-11-30)

Built on `shell-3` as planned, commit `3314024`. App only.

- **The drawer** leaves by sliding only. Rune fades whatever leaves, inside `rune-motion`, so the closed drawer stays drawn, whole and inert, slides out by its width for `SLIDE_SECS` and then goes with no transition (`Drawer::leaving`, `drawer::leave`, `drawer::left` from `state::poll`). Every way it closes does this: Esc, a press in the page, View, a post's details.
- **A press in the page with the drawer open** closes the drawer and does nothing else (`state::covered` and `pressed_outside` count the drawer).
- **A right-click on another line while a menu is open** closes the menu and opens that line's in one press (`state::secondary_outside`); on the menu's own line or off the writing it only closes.
- **Scroll bars** (`crate::scroll_bar`, Rune's native style, inside): shown while the pointer is over the list, with no fade, hold, widening or eased color. The drawer, Sites, a menu's list and the chooser use it.
- **The stale effort was real.** A `rubric/drafter` answer asked when Settings opened was applied over a choice made before it came back: `xhigh` came back as `high`, a choice with no effort took the old one, the name went back. A choice now turns the pending question into one that keeps only the tool's models (`apply_settings_drafter`). The test fails on the old code.
- **A page attached while hidden** (Sites open, or the writing alone) was parked at the window's size in points, mid-window at scale 2. It is parked in pixels (`state::attached_bounds`, tested at scales 1 and 2).
- **Found out, nothing built.** After a crash the page comes back at the same step, address and frame, scrolled to the top. `Sample` will need: the server's sample page loaded into the frame without the app taking it for the post's address, the strip in its Sample form, and a press in it that moves nothing in the writing. The `Gdk-CRITICAL _gdk_frame_clock_freeze` line is wry's: it wraps the app's X11 window as a foreign GTK window with no frame clock, and GTK warns once at start (read from wry 0.57.2's source, no backtrace). `Error: Connection is disposed` on close is on `main` too: the server closes the editor's connection with a request still being handled, `vscode-jsonrpc` logs the failure over the closed connection, and that throws as an unhandled rejection. The fix is in `src/server/`, not made.
- **Not fixed, needs Rune:** a hover that changes because something closed under a pointer that has not moved is drawn a frame late (View after Esc, the quiet line after a post's details close; two frames for a drawer row's `···`). Rune notices hover while it lays out a frame and tells the app on the next; its own `.hover()` paint is late in the same case and on a plain leave.
- **Measured** (the typing measure, median / p95 in ms, each drawn in 1 frame before and after): hover a toolbar button 0.118 / 0.122, its key 0.453 / 0.470, hover a drawer row 0.313 / 0.338, its key 0.277 / 0.292, hover a menu row 0.114 / 0.120, its key 0.116 / 0.118. No typing number rose. `drawer_switch` rose from 0.33 to 0.38 ms median, the drawer drawn whole on the frame that closes it. `cargo test` 405 (176 unit, 229 headless); ignored 13 of 13.
- **Seen** (the builder, a private Xvfb, the stub): the drawer sliding out whole on a press in the page with the page and caret still; a menu moving between lines in one right-click; the page back after its process was killed. David tried it natively and kept it. **Not seen:** the stale effort by hand.

### Sittings 18 to 21: the site's theme picker (2026-11-30)

Built on `theme`, ending at commit `1d4d7c0`; the plan, the decisions and David's notes are in [app-theme.md](app-theme.md).

- **The server.** `rubric/themes { site: true, words? }` answers with no document open: the themes and pieces, `current`, `post`, and `sample`, the address of a sample post it draws into `content/posts/rubric-sample/` on every such request. The sample is the catalog's `page/sample.md` under its own front matter (never listed, no sitemap, marked `rubric.sample`), gone when the server stops and from every build, and never written over or removed where the writer has a page of their own. Its page never follows the cursor to another page (`rubric-live.js`, the `rubric-sample` mark in `baseof.html`). When the list closes with no editor holding `rubric.md`, the server reads the file before it redraws, so no frame is drawn in the old theme.
- **The app** (`site_theme.rs`): the picker over the writing pane, from the drawer's palette or `Ctrl+Shift+T`. Rows of three color blocks, the name as shown (`Gruvbox dark`) and the sentence; walking restyles the page; a press or Return writes the theme line and stays; Esc or the `x` closes and puts back a row only looked at. `Colors` lists the palettes, the theme's own first, and writes or removes `palette=`, keeping other swapped pieces; a theme chosen drops every swap. The field filters, and orders by fit after 300 ms when nothing matches. Under 460 points a row is the blocks and the name. In page-only view it is a 300-point column. The page shows the sample when the open post has under 50 words, else the post; the `file-text` control flips it. A press in the page does nothing while it is open.
- **The line writer** (`settings::with_theme_line`, `write_theme_line`) reads `rubric.md` by the rules of `src/core/scan.ts`, replaces only the theme line, writes whole by rename, and refuses a name or piece that is not one word.
- **Found on the way.** A Down felt late because the row's shade faded in over about 58 frames: `walk_to` had left Rune's default color motion on. It is one frame now, about 4 ms from the key on Xvfb. The page follows 390 to 465 ms after a Down (the server's wait, Hugo's rebuild, the swap), which is the server's to shorten. `rubric new` writes a first post, so "no post" is never true on the first day, which is why the sample goes by the open post's length. An answer asked before a choice could put the old theme back in memory; answers older than the last write no longer do. The server's `Connection is disposed` on close is fixed (`quiet` in `main.ts`).
- **Left.** Esc with the View menu open over the picker closes the picker. The sample has no picture. The named colors and the `Type`, `Size` and `Pieces` lines of Neovim's picker are not shown. The themes' names and sentences need their pass ("The themes' names" in the plan). A writer's page made at the sample's address after the sample was drawn keeps the sample's picture beside it.
- **Measured.** `cargo test` 438 (186 unit, 252 headless), ignored 13 of 13; `bun test` 364 in 24 s; typing `type_mid` 0.41 ms median before and after, a Down in the picker 0.61 ms and 1 frame.
- **Seen:** David ran each sitting natively and keeps it. **Not seen:** ordering by the real Jev, a failed write, dark themes' blocks beside the design.

### Sittings 22 and 23: Codex, Antigravity and Pi (2026-11-30)

Commit `2387814`; the plan, the find-outs and what was built are in [app-tools.md](app-tools.md).

- **One record a tool** in `src/server/harness.ts` (`TOOLS`); no function branches on a name, and the tests that existed passed before a third tool went in.
- **What holds each.** Codex: no tool features, a model catalog with tools removed. Pi: `--no-tools`. Antigravity: a `PreToolUse` hook in the draft's folder, which fails closed when its command cannot run. Codex and Pi draft fast only, since neither can be held to a folder with tools.
- **Found on the way.** A summary of five tools tried was taken for "web search is the one gap" when the tool listed 60; a second review caught it and the find-outs were redone. A copy of Pi's `auth.json` lost a renewed token and signed the writer out. Pi lists models a sign-in cannot use.
- **Measured.** `bun test` 388 in 24 s; `cargo test` 444 (186, 2, 256). A fast draft: Codex 15.8 s, Pi 30.8 s, Antigravity 26.0 s, each on its cheapest model.
- **Seen:** David tried it in the app and keeps it. **Not seen:** Antigravity with tools through the server; any of it on a Mac.

### Sitting 24: first run, what is missing is said (2026-11-30)

Commit `666bb5d`; what was built is in [app-first-run.md](app-first-run.md), "Sitting 24, as built".

- **A key is proved without a question.** `GET /v1/models` with the key tells ok from refused (401 or 403) from unreachable, and asks Jev no question. A refused key met while writing is now told apart from an unreachable Jev, so the fix (`Settings`) is offered only where it helps.
- **Hugo no longer holds the server's start.** Before, the site's process fetched Hugo before it took an editor, so a slow fetch could outlast the app's 30 s wait and the page stayed empty with the reason in the terminal. Editors attach first now; Hugo comes after and every editor is told.
- **The default drafter follows what is installed.** A writer with only Codex no longer meets `claude is not installed`. With `--stub` the default stays Claude Code, so the stub never says `No drafting tool` from the server; the app's own check of the tools still does.
- **Seen:** David tried it in the app and keeps it. **Not recorded:** the test counts, the typing measure and how many live key checks ran (the plan allowed six). **Not seen:** what the live `/v1/models` answers to a made-up key (the tests use a stand-in server); the sheet at HiDPI.

### Sitting 25: problems in the writing (2026-11-30)

What was built is in [app-first-run.md](app-first-run.md), "Sitting 25, as built". Step 4 is done with it.

- **Neovim had no fixes before.** The server offered no code actions, so a fix existed nowhere; one function now serves the app's Tab and Neovim's code actions.
- **A version on every answer, and the right one.** The server read the text, waited on its write, then labeled the answer with the newest version. A key typed in that wait made old ranges look current, and a Tab fix could land on the wrong bytes. The label is now read with the text; `test/workspace.test.ts` fails on the old code. Found in review, not by the builder's tests.
- **The underline is solid.** Rune at the pin has no dotted one; a fake one drawn over the text would lag scrolling and wrapping.
- **Measured** (the builder): `type_mid` 0.235 ms median before, 0.232 after; a problem line 0.205. `bun test` 398 in 25 to 28 s; `test:slow` 11 of 11; `cargo test` 191 unit and 264 headless. `tests/server.rs` fails one test on every branch since `2387814`, which tracked `sites/app-slice/parts/`.
- **Seen:** David tried it natively and keeps it; the reviewer drew it in Paper and Ink. **Not seen:** problems in `rubric.md` in the app, HiDPI, the real Jev.

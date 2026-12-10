//! Rubric's app: the writing beside the page, on Rune.

pub mod band;
pub mod calendar;
pub mod chrome;
pub mod chromium;
pub mod chooser;
pub mod draft;
pub mod drawer;
pub mod editor;
pub mod fonts;
pub mod ghost;
pub mod icons;
pub mod inline;
pub mod insert;
pub mod rubric;
pub mod links;
pub mod look;
pub mod lsp;
pub mod markdown;
pub mod marks;
pub mod page;
pub mod panel;
pub mod part;
pub mod parts;
pub mod position;
pub mod post;
pub mod posts;
pub mod problems;
pub mod publish;
pub mod settings;
pub mod site_theme;
pub mod studio;
pub mod site_window;
pub mod sites;
pub mod split;
pub mod spell;
pub mod starters;
pub mod tags;
pub mod state;
pub mod theme;
pub mod tip;
pub mod toolbar;
pub mod trace;
pub mod vim;

use rune::{Cursor, Curve, Cx, Easing, El, Phase, ScrollSpec, Spring, Transition, col, el, row, text, text_input};
use rune_kit::{Kit, PaletteSeed, popover};

use panel::{Item, Panel, Row};

use state::State;
use tip::Tip;
use theme::Palette;

/// The writing column's widest at 100% zoom, in points: the design's 540 and the pane's padding.
pub const COLUMN: f32 = 540.0 + 2.0 * PAD;

/// The writing column's widest at writing zoom `scale`, so a line holds the same words whenever
/// the pane is wide enough.
pub fn column_width(scale: f32) -> f32 {
    540.0 * scale + 2.0 * PAD
}
/// The writing pane's padding at the sides, and the column's top.
const PAD: f32 = 24.0;
const TOP: f32 = 56.0;

/// The divider's width, in points.
pub const DIVIDER: f32 = 6.0;

/// The title row's height, in points.
pub const TITLE: f32 = 40.0;

/// The status line's height, under the writing.
pub const STATUS: f32 = 40.0;
/// The Vim shelf's height, the page band's.
pub const SHELF: f32 = band::HEIGHT;

/// Every word button's height, on a fill or in a hairline (Create, Save, Cancel, Use <today>):
/// the Settings window's rows and the toolbar's buttons are this tall, so a word beside an icon
/// or a field lines up with it.
pub const BUTTON: f32 = 26.0;

/// Rune's kit, colored from the app's theme, for what the kit draws (the panels' surface).
/// A list's scroll bar: a thin thumb over its right edge while the pointer is over the list,
/// shown and hidden at once, with no fade, widening or easing of its color.
#[track_caller]
pub fn scroll_bar(k: &Kit, key: &str, viewport: El) -> El {
    use rune_kit::ScrollBar;
    viewport.key(key).scroll_bar_styled(rune_kit::ScrollBarStyle::native(k.c.border_base, k.c.border_strong).inside())
}

pub fn kit(p: &Palette) -> Kit {
    let mut k = Kit::from_palette(PaletteSeed { bg: p.pop, fg: p.ink, accent: p.accent });
    k.c.surface_raised = p.pop;
    k.c.text_base = p.ink;
    k.c.text_strong = p.ink;
    k.c.text_weak = p.ink2;
    k.c.text_muted = p.ink2;
    k.c.text_faint = p.ink3;
    k.c.hover = p.hover;
    k.c.border_base = p.line;
    k
}

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    let sys_dark = cx.system_dark();
    let p = s.look.palette;
    let sync_sys = |mut w: El| -> El {
        if s.system_dark != sys_dark {
            w = w.child(
                el().key(format!("sys-dark-{sys_dark}")).absolute(0.0, 0.0).w(0.0).h(0.0)
                    .on_mount(move |s: &mut State, tx| {
                        tx.color_motion(Spring::NONE);
                        state::apply_system_dark(s, sys_dark);
                    }),
            );
        }
        w
    };
    if s.sites.open {
        let (window, mut layer) = sites::view(s);
        layer.extend(settings_scrim(s));
        layer.extend(tip::layer::<State>(toolbar::tip_shown(s), &p));
        return at_once(rune_kit::root(sync_sys(window), layer))
            .on_window_focus(|s: &mut State, focused, tx| state::window_focused(s, focused, tx));
    }
    let scale = cx.env().scale;
    let slide = s.view_slide.get();
    let room = (s.width - DIVIDER).max(0.0);
    let left = (room * s.split).round();
    // Target geometry for the page element itself (drives Rune's spring or 140 ms drawer tween).
    let cover_page_only = left == 0.0 && s.left_cover > 0.0;
    let cover_w = if cover_page_only {
        s.left_cover.min(s.width)
    } else {
        (s.left_cover - left - DIVIDER).max(0.0)
    };
    let page_x = if cover_page_only { cover_w } else { left + DIVIDER + cover_w };
    let page_w = if cover_page_only {
        (s.width - cover_w).max(0.0)
    } else {
        (room - left - cover_w).max(0.0)
    };
    // Geometry of what sits under the native web view: held in place while the web view slides
    // over it (closing writing / drawer / cover), or laid out in its final place from Frame 0
    // when the web view recedes to uncover it.
    let shown_left = slide.and_then(|v| v.under_left).unwrap_or(left);
    let eff_cover = s.left_cover.max(slide.map_or(0.0, |v| v.hold_cover));
    let shown_cover_page_only = shown_left == 0.0 && eff_cover > 0.0;
    let shown_cover_w = if shown_cover_page_only {
        eff_cover.min(s.width)
    } else {
        (eff_cover - shown_left - DIVIDER).max(0.0)
    };
    let instant_under = slide.is_some_and(|v| v.instant_under);
    // A hairline in the middle of a wider grip.
    let mut divider = row().key("divider").w(DIVIDER).h_full().fill(p.bg).justify_center().cursor(Cursor::ResizeColumn)
        .child(el().w(1.0).h_full().fill(p.line))
        .on_drag(|s: &mut State, d, tx| {
            s.view_slide.set(None);
            if d.phase == Phase::Down {
                d.data = s.split;
            }
            s.split = split::dragged(d.data, d.dx, (s.width - DIVIDER).max(1.0));
            // At the left edge the writing is 0 wide and loses focus; when it shows again,
            // typing goes back to it.
            if d.phase == Phase::Up && s.split > 0.0 {
                tx.focus("editor", false);
            }
        });
    if instant_under {
        divider = divider.instant_changes();
    }
    let wide_status = wide_status(s);
    let page_h = (s.height - TITLE - if wide_status { STATUS } else { 0.0 }).max(0.0);
    let sheet = state::page_sheet(s, [page_x, TITLE, page_w, page_h]);
    let page_bg = if sheet.on_ground || s.page_life.stopped || s.page_problem.is_some() {
        p.ground
    } else if slide.is_some() {
        p.bg.alpha(0.0)
    } else {
        p.bg
    };
    let mut page = el().key("page").absolute(page_x, 0.0).w(page_w).h_full()
        .fill(page_bg)
        .on_layout(move |s: &mut State, rect| {
            state::page_laid_out(s, rect, scale);
        });
    if let Some(problem) = &s.page_problem
        && page_w >= 1.0
    {
        page = page.child(page_problem_view(problem, s.hugo_retrying, &p));
    }
    // Chromium's page, drawn here: under the Draft strip.
    if let Some((surface, popup)) = s.page.as_ref().map(|pg| pg.surfaces())
        && state::page_shown(s)
        && page_w >= 1.0
    {
        let [sx, sy, sw, sh] = sheet.rect;
        page = page.child(chromium_view(s, surface, popup, [sx - page_x, sy - TITLE, sw, sh]));
    }
    let band_label = band::label(s);
    // The Draft strip over the page's top, at the pane's width whatever the page's zoom.
    if let Some((label, glyph)) = band_label
        && page_w >= 1.0
    {
        page = page.child(band::view(label, glyph, &p));
    }
    // The strip came or went: the web view takes its new bounds in this frame, before painting.
    let band_shown = band_label.is_some();
    if band_shown != s.band_synced {
        page = page.child(
            el().key(format!("page-band-sync-{band_shown}"))
                .absolute(0.0, 0.0)
                .w(0.0)
                .h(0.0)
                .on_mount(move |s: &mut State, tx| {
                    state::band_changed(s, band_shown, tx.scale());
                }),
        );
    }
    page = match slide.map(|v| v.curve) {
        None => page.instant_changes(),
        Some(state::SlideCurve::Spring) => page.animated_changes(),
        Some(state::SlideCurve::DrawerOpen) => page.animated_changes().frame_motion(Curve::tween(drawer::SLIDE_SECS, Easing::EASE_OUT)),
        Some(state::SlideCurve::DrawerClose) => page.animated_changes().frame_motion(Curve::tween(drawer::SLIDE_SECS, Easing::EASE_IN)),
    };
    let mut writing_pane = writing(s, !wide_status).w(shown_left);
    if instant_under {
        writing_pane = writing_pane.instant_changes();
    }
    let mut panes = row().key("panes").w_full().grow(1.0).min_h(0.0)
        .fill(if slide.is_some() { p.pane } else { p.bg })
        .child(writing_pane);
    if !shown_cover_page_only {
        panes = panes.child(divider);
    }
    if shown_cover_w > 0.0 {
        panes = panes.child(
            el().key("page-cover").w(shown_cover_w).h_full().fill(p.pane)
                .border_sides([0.0, 1.0, 0.0, 0.0], p.line)
                .instant_changes(),
        );
    }
    let mut panes = panes.child(page);
    // A change of view slides the panes, writing and page together.
    if slide.is_some() {
        panes = panes.animated_changes();
    }
    let mut window = col().key("window").w_full().h_full().fill(p.bg)
        .on_any_press(|s: &mut State, _, p, _| {
            // A press on the page is the page's (`chromium_view`).
            if s.page.is_some() && inside(s.page_view, p.window_x, p.window_y) {
                return;
            }
            state::app_pressed(s);
        })
        .on_layout(|s: &mut State, rect| {
            if (s.width - rect[2]).abs() > 0.5 || (s.height - rect[3]).abs() > 0.5 {
                s.view_slide.set(None);
            }
            s.width = rect[2];
            s.height = rect[3];
            toolbar::sync_cover(s);
        });
    for edge in toolbar::window_side_resize_edges(s) {
        window = window.child(edge);
    }
    let mut window = window
        .child(toolbar::bar(s))
        .child(panes);
    // Page-only view: the theme picker in the column the page gave up.
    if site_theme::in_column(s) {
        window = window.child(site_theme::view(s));
    } else if crate::parts::in_column(s) {
        window = window.child(crate::parts::view(s));
    }
    if wide_status && let Some(line) = status(s) {
        window = window.child(line.instant_changes());
    }
    for edge in toolbar::window_bottom_resize_edges(s) {
        window = window.child(edge);
    }
    // Draft lines: a 2-point bar 18 points left of the writing, and the state's word at the
    // line's right end when the line's text does not reach it. Lines scrolled out of the writing
    // viewport draw nothing.
    let ed = s.editor_rect;
    if ed[2] > 0.0 && s.pane[2] > 0.0 && !s.draft_marks.is_empty() && !s.site_theme.open && !s.rubric.open && !s.parts.open {
        let pane_top = s.pane[1];
        let pane_bottom = writing_bottom(s);
        let bar_x = (ed[0] - 18.0).max(s.pane[0] + 2.0);
        for m in &s.draft_marks {
            let Some(b) = s.draft_boxes.get(&m.line) else { continue };
            let y = ed[1] + b.dy;
            let h = b.h;
            if y < pane_top || y + h > pane_bottom {
                continue;
            }
            window = window.child(draft_edge(m.line, &m.status, &p, bar_x, y, h));
            // The state and its actions at the line's right end; a line that wraps or has no
            // room for them shows none, and the bottom line says it.
            let (status, w) = line_status(s, m.line, &m.status, &p);
            if w > 0.0 && !b.wrapped && b.text_w + 12.0 + w <= ed[2] {
                let lx = (ed[0] + ed[2] - w).max(ed[0]);
                window = window.child(status.absolute(lx, y).h(h).center_y());
            }
        }
    }
    // Rubric's Text: each frame part's scope at its `:::` line's right end, in 12 `ink3`, when the
    // line's text does not reach it; nothing on a wrapped line or one scrolled out of view.
    if ed[2] > 0.0 && s.pane[2] > 0.0 && !s.rubric.boxes.is_empty() && !s.rubric.open && !s.site_theme.open && !s.parts.open && crate::rubric::is_doc(s) {
        let pane_top = s.pane[1];
        let pane_bottom = writing_bottom(s);
        for (line, label) in crate::rubric::scope_marks(s) {
            // A line's draft status owns the right end while drafting, ready, or failed.
            if s.draft_marks.iter().any(|m| m.line == line) {
                continue;
            }
            let Some(b) = s.rubric.boxes.get(&line) else { continue };
            let y = ed[1] + b.dy;
            let label_w = draft::caption_width(&label);
            if b.wrapped || y < pane_top || y + b.h > pane_bottom || b.text_w + 12.0 + label_w > ed[2] {
                continue;
            }
            window = window.child(
                row().key(format!("rubric-scope-line-{line}")).absolute((ed[0] + ed[2] - label_w).max(ed[0]), y).h(b.h).center_y()
                    .child(text(label).font(fonts::caption(400.0)).color(p.ink3)),
            );
        }
    }
    // Same-frame layout sync when writing zoom changes: runs inside `deliver_mounts` after
    // `"editor"` lays out at the new size and before painting, so draft boxes and `quiet_rect`
    // never draw a frame at the old size.
    if s.writing_zoom != s.writing_zoom_synced {
        window = window.child(
            el().key(format!("writing-zoom-{}", s.writing_zoom))
                .absolute(0.0, 0.0)
                .w(0.0)
                .h(0.0)
                .on_mount(|s: &mut State, tx| state::writing_zoom_mounted(s, tx)),
        );
    }
    let wz = s.writing_scale();
    // The pick, dimmed, right after the caret; the caret is read only while there is one, so
    // the view does not re-run on every caret move.
    if let Some(g) = state::showing(s).filter(|_| !s.site_theme.open && !s.rubric.open && !s.parts.open)
        && let Some([x, y, w, _]) = cx.caret("editor")
    {
        window = window.child(
            text(ghost::line(&g.active().show).to_string()).key("ghost").font(fonts::writing_at(wz)).color(p.ink3).absolute(x + w, y),
        );
    }
    // An empty block's starter, faded, laid over the lines under its opening line while the
    // caret is at that line's end; it covers only as many lines as it has, inside the pane.
    if !s.site_theme.open
        && !s.rubric.open
        && !s.parts.open
        && s.panels.is_empty()
        && s.split > 0.0
        && let Some(st) = starters::shown(&s.edit.text, s.edit.focus, &s.starters)
        && let Some([_, y, _, h]) = cx.caret("editor")
        && let Some(ed) = cx.layout("editor")
    {
        let top = y + h;
        let bottom = writing_bottom(s);
        let room = ((bottom - top) / h.max(1.0)).floor().max(0.0) as usize;
        let mut over = col().key("starter").absolute(ed[0], top).w(ed[2]).fill(p.pane);
        for (i, l) in starters::lines(&s.edit.text, st).into_iter().take(room).enumerate() {
            over = over.child(
                row().key(format!("starter-{i}")).w_full().h(h).center_y()
                    .child(text(l).font(fonts::writing_at(wz)).color(p.ink3).truncate().shrink()),
            );
        }
        window = window.child(over);
    }
    // Vim outside Insert: the block at a line's end, where there is no character to draw it on.
    if vim_block(s)
        && s.split > 0.0
        && !s.site_theme.open
        && !s.rubric.open
        && !s.parts.open
        && s.edit.text[s.vim.block_at(&s.edit)..].chars().next().is_none_or(|c| c == '\n')
        && let Some([x, y, _, h]) = cx.caret("editor")
    {
        // As tall and as high as the block a character's span draws in the line; none once the
        // line scrolls out of the writing's view (as the draft lines' edges).
        let (top, height) = (y + h * 0.05, h * 0.8);
        if top >= s.pane[1] && top + height <= writing_bottom(s) {
            window = window.child(el().key("vim-block").absolute(x, top).w(fonts::BODY * wz * 0.5).h(height).radius(2.0).fill(p.accent));
        }
    }
    let mut layer = Vec::new();
    // The drawer sits below the toolbar over the left 300 points, sliding in and out in 140 ms.
    layer.extend(drawer::view(s));
    // A post's menu (or its Delete confirmation step) opens inside the drawer above its rows.
    if drawer::menu_open(s) {
        let h = (s.height - TITLE).max(0.0);
        // Outside the drawer, the toolbar included, a press closes the menu with the drawer;
        // elsewhere in the drawer, the menu alone. Neither goes further.
        layer.push(
            el().key("drawer-menu-scrim-out")
                .absolute(0.0, 0.0)
                .w(s.width)
                .h(s.height)
                .on_press(|s: &mut State, tx: &mut rune::Tx| drawer::close(s, tx))
                .on_secondary_press(|s: &mut State, _, tx| drawer::close(s, tx)),
        );
        layer.push(
            el().key("drawer-menu-scrim")
                .absolute(0.0, TITLE)
                .w(drawer::WIDTH)
                .h(h)
                .on_press(|s: &mut State, tx: &mut rune::Tx| drawer::close_menu(s, tx))
                .on_secondary_press(|s: &mut State, _, tx| drawer::close_menu(s, tx)),
        );
        let rect = drawer::current_menu_rect(s);
        layer.push(panel_view(s, &s.panels[0], 0, rect, None));
    } else if crate::rubric::menu_open(s) {
        // A press outside a Layout row's menu closes it, and goes no further.
        layer.push(rune_kit::scrim_tx("panel-scrim", crate::rubric::close_menu));
        layer.push(panel_view(s, &s.panels[0], 0, crate::rubric::menu_rect(s), None));
    } else if crate::site_theme::menu_open(s) {
        // A press outside a custom theme's menu closes it, and goes no further.
        layer.push(rune_kit::scrim_tx("panel-scrim", crate::site_theme::close_menu));
        layer.push(panel_view(s, &s.panels[0], 0, crate::site_theme::menu_rect(s), None));
    } else if crate::parts::menu_open(s) {
        // A press outside a Parts row's menu closes it, and goes no further.
        layer.push(rune_kit::scrim_tx("panel-scrim", crate::parts::close_menu));
        layer.push(panel_view(s, &s.panels[0], 0, crate::parts::menu_rect(s), None));
    } else if toolbar::view_open(s) {
        layer.push(rune_kit::scrim_tx("panel-scrim", |s: &mut State, tx| {
            let prev_cover = s.left_cover;
            look::close_panels(s);
            state::begin_cover_slide(s, tx.scale(), false, prev_cover);
            if s.split > 0.0 || s.site_theme.open {
                tx.focus(toolbar::writing_keys(s), false);
            }
        }));
        let rect = toolbar::view_rect(s);
        layer.push(panel_view(s, &s.panels[0], 0, rect, None));
    } else if post::open(s) {
        layer.push(rune_kit::scrim_tx("panel-scrim", |s: &mut State, tx| {
            post::close(s, tx);
        }));
        let placed = panel::place(post::anchor_rect(s), s.pane, &s.panels);
        // Leave out beside the details, or in their place in a narrow pane.
        let shown = if placed.replaced { &s.panels[1..] } else { &s.panels[..] };
        let first = usize::from(placed.replaced);
        for (n, (p, rect)) in shown.iter().zip(&placed.rects).enumerate().skip(1) {
            layer.push(panel_view(s, p, first + n, *rect, None));
        }
        if let Some(rect) = placed.rects.first() {
            let back = placed.replaced.then(|| s.panels[0].name.as_str());
            layer.push(panel_view(s, &shown[0], first, *rect, back));
            // The Date field's month: a press outside it closes it alone and goes no further.
            if let Some(pk) = s.date_picker
                && let Some(month) = date_picker_view(s, pk, *rect)
            {
                layer.push(rune_kit::scrim_tx("date-picker-scrim", |s: &mut State, tx| post::close_picker(s, tx)).preserve_focus_on_press(true));
                layer.push(month);
            }
        }
    } else if !s.panels.is_empty() && !s.anchor_wait {
        // A press outside a line's menus closes them, as Esc does, and goes no further; a
        // right-click on another line of the writing opens that line's menu in its place.
        // The panels that open by themselves have none: a press goes where it would.
        let inline = crate::inline::showing(s);
        if !inline {
        layer.push(
            el().key("panel-scrim").role("none").absolute(0.0, 0.0).w_full().h_full()
                .on_press(|s: &mut State, tx: &mut rune::Tx| {
                    state::pressed_outside(s, tx);
                })
                .on_secondary_press(|s: &mut State, p, tx| state::secondary_outside(s, p.x, p.y, tx))
                .wheel_scrolls("writing")
                .preserve_focus_on_press(true),
        );
        }
        // The editor panels, in the layer above the window's, hang from the left edge of their
        // line's text and its bottom, taken when they open: a caret moving along the line (a
        // setting written) leaves them where they are; scrolling and a resize move them with it.
        let ed = s.editor_rect;
        let (at, start) = state::caret_line_start(s);
        let kept = s.anchor.filter(|a| a.holds(at, start, ed[2]));
        // Opened from a List row's `···`, they hang from it.
        let from_list = crate::rubric::panel_anchor(s);
        // A problem's or a misspelled word's tip hangs under its word, and stays there for a
        // frame with no caret (a press on one of its rows takes the writing's focus).
        // The picks hang under the caret, where their ghost starts.
        let picks = s.panels[0].id == crate::inline::PICKS;
        let tip = picks || matches!(s.panels[0].id.as_str(), crate::inline::PROBLEM | crate::inline::SPELL);
        let at_word = (s.version, s.edit.focus);
        let word = match tip.then(|| cx.caret("editor")) {
            Some(Some(c)) => {
                let x = if picks { c[0] + c[2] } else { crate::inline::word_x(s, c[0]) };
                let r = [x.max(ed[0]), c[1], 1.0, c[3]];
                s.inline.word_at.set(Some((at_word, r)));
                Some(r)
            }
            Some(None) => s.inline.word_at.get().filter(|(k, _)| *k == at_word).map(|(_, r)| r),
            None => {
                s.inline.word_at.set(None);
                None
            }
        };
        let line = match (from_list.or(word), kept, kept.is_none().then(|| cx.caret("editor")).flatten()) {
            (Some(r), _, _) => r,
            (None, Some(a), _) => [ed[0], ed[1] + a.dy, 1.0, a.h],
            (None, None, Some(c)) if ed[2] > 0.0 => [ed[0], c[1], 1.0, c[3]],
            (None, None, Some(c)) => c,
            // Before anything was laid out, the top of the column.
            (None, None, None) => s.anchor.map_or([s.pane[0] + PAD, s.pane[1] + TOP, 1.0, fonts::line_at(wz)], |a| [ed[0], ed[1] + a.dy, 1.0, a.h]),
        };
        if from_list.is_none() && word.is_none() {
        window = window.child(
            el().key("panel-anchor").absolute(line[0], line[1]).w(1.0).h(line[3])
                .on_layout(move |s: &mut State, rect| {
                    let width = s.editor_rect[2];
                    if width > 0.0 && !s.anchor.is_some_and(|a| a.holds(at, start, width)) {
                        s.anchor = Some(state::Anchor { line: at, start, width, dy: rect[1] - s.editor_rect[1], h: rect[3] });
                    }
                }),
        );
        }
        // The drafter's chooser takes the menu's place, hung from the line as a first panel is.
        let chooser = s.panels.get(1).is_some_and(|p| p.chooser.is_some());
        let placed = if chooser {
            panel::Placed { replaced: true, ..panel::place(line, s.pane, &s.panels[1..]) }
        } else {
            panel::place(line, s.pane, &s.panels)
        };
        let shown = if placed.replaced { &s.panels[1..] } else { &s.panels[..] };
        let first = usize::from(placed.replaced);
        for (n, (p, rect)) in shown.iter().zip(&placed.rects).enumerate() {
            let back = (placed.replaced && n == 0).then(|| if chooser { p.name.as_str() } else { s.panels[0].name.as_str() });
            layer.push(panel_view(s, p, first + n, *rect, back));
        }
    }
    if let Some(sheet) = &s.jev_key_sheet {
        layer.push(
            el().key("key-sheet-scrim")
                .role("none")
                .absolute(0.0, 0.0)
                .w_full()
                .h_full()
                .fill(rune::Color::from_oklab([0.0, 0.0, 0.0, 0.24]))
                .preserve_focus_on_press(true)
                .on_press(|_: &mut State| {}),
        );
        layer.push(key_sheet_view(s, sheet, &p));
    }
    layer.extend(settings_scrim(s));
    layer.extend(tip::layer::<State>(toolbar::tip_shown(s), &p));
    at_once(rune_kit::root(sync_sys(window), layer))
        .on_window_focus(|s: &mut State, focused, tx| state::window_focused(s, focused, tx))
}

fn inside(r: [f32; 4], x: f32, y: f32) -> bool {
    x >= r[0] && y >= r[1] && x < r[0] + r[2] && y < r[1] + r[3]
}

/// Chromium's page at `at` in the page pane, drawn from `surface` at one texel per device pixel,
/// with an open `<select>` from `popup` over it. Pointer and keys go to the page; a press while
/// something is open over the window closes that instead, and window-wide chords stay the app's.
fn chromium_view(s: &State, surface: &rune::NativeSurface, popup: &rune::NativeSurface, at: [f32; 4]) -> El {
    use rune::{Align, Phase, SurfaceFit};
    let send = |s: &State, input: chromium::Input| {
        if let Some(page) = &s.page {
            page.input(input);
        }
    };
    let mut view = el().key(PAGE_VIEW).absolute(at[0], at[1]).w(at[2]).h(at[3])
        .focusable(true)
        .no_focus_ring()
        .native_surface(surface, SurfaceFit::Fill)
        .surface_anchor(Align::Start, Align::Start)
        .surface_unscaled(true)
        .cursor(s.page_cursor)
        .on_layout(|s: &mut State, rect| s.page_view = rect)
        // The page holds the keys while its element has Rune's focus.
        .on_focus_change(move |s: &mut State, focused, _| {
            s.page_has_keys = focused;
            send(s, chromium::Input::Focus(focused));
        })
        .on_pointer_move_local(move |s: &mut State, p: rune::PointerEvent, tx| {
            if !p.pressing {
                send(s, chromium::Input::Move { x: p.x, y: p.y, mods: tx.mods(), pressed: false });
            }
        })
        .on_hover_change(move |s: &mut State, inside, _| {
            if !inside {
                send(s, chromium::Input::Leave);
            }
        })
        .on_drag(move |s: &mut State, d, tx| {
            let mods = tx.mods();
            match d.phase {
                Phase::Down => {
                    // Something open over the window: the press closes it and goes no further.
                    if state::covered(s) {
                        d.data = 1.0;
                        state::page_pressed_covered(s, tx);
                        return;
                    }
                    d.data = 0.0;
                    state::page_pressed_tx(s, tx);
                    tx.focus(PAGE_VIEW, false);
                    send(s, chromium::Input::Focus(true));
                    send(s, chromium::Input::Button { x: d.x, y: d.y, button: tx.button(), up: false, clicks: d.clicks, mods });
                }
                _ if d.data != 0.0 => {}
                Phase::Move => send(s, chromium::Input::Move { x: d.x, y: d.y, mods, pressed: true }),
                Phase::Up => send(s, chromium::Input::Button { x: d.x, y: d.y, button: tx.button(), up: true, clicks: d.clicks, mods }),
            }
        })
        .on_wheel(move |s: &mut State, w: rune::WheelEvent, _| {
            // Ctrl+wheel steps the page's zoom (down, positive, pulls back), never the page's own.
            if w.mods.ctrl {
                let steps = if w.precise { -w.dy as f64 / 40.0 } else { -(w.dy.signum() as f64) };
                let pointer = (s.page_view[0] + w.x, s.page_view[1] + w.y);
                state::page_wheel_zoom(s, steps, pointer);
                toolbar::refresh_view_panel(s);
            } else {
                send(s, chromium::Input::Wheel { x: w.x, y: w.y, dx: w.dx, dy: w.dy, mods: w.mods, precise: w.precise });
            }
            true
        })
        .on_key(move |s: &mut State, ev: &rune::KeyEvent, tx| {
            // A window-wide chord goes to the app, and the keys with it.
            if toolbar::window_chord(ev) {
                s.page_has_keys = false;
                send(s, chromium::Input::Focus(false));
                tx.focus(toolbar::writing_keys(s), false);
                tx.send_key(ev.clone());
                return true;
            }
            send(s, chromium::Input::Key(ev.clone(), true));
            true
        })
        .on_key_up(move |s: &mut State, ev: &rune::KeyEvent, _| {
            send(s, chromium::Input::Key(ev.clone(), false));
            true
        });
    if let Some([x, y, w, h]) = s.page_popup {
        view = view.child(
            el().key("page-popup").absolute(x, y).w(w).h(h)
                .native_surface(popup, SurfaceFit::Fill)
                .surface_anchor(Align::Start, Align::Start)
                .surface_unscaled(true),
        );
    }
    // The input method's window hangs from the page's caret while the page has the keys.
    if s.page_has_keys {
        let [x, y, w, h] = s.page_ime.unwrap_or([0.0, 0.0, 1.0, 16.0]);
        view = view.child(el().key("page-ime").absolute(x, y).w(w.max(1.0)).h(h.max(1.0)).ime_cursor());
    }
    view
}

/// The key of Chromium's page element.
pub const PAGE_VIEW: &str = "page-view";

/// The input method's composition for Chromium's page while it has the keys (`App::on_ime`).
pub fn page_ime(s: &mut State, ime: &rune::Ime, _: &mut rune::Tx) -> bool {
    let Some(page) = s.page.as_ref().filter(|_| s.page_has_keys) else { return false };
    match ime {
        rune::Ime::Preedit(text, cursor, _) => {
            let selection = cursor.map(|c| chromium::utf16_range(text, c));
            page.input(chromium::Input::Compose(text.clone(), selection));
        }
        rune::Ime::Commit(text) => page.input(chromium::Input::Commit(text.clone())),
        _ => return false,
    }
    true
}

/// While Settings or Publish is open, a press anywhere in this window closes it and does nothing
/// else; the wheel still scrolls the writing.
fn settings_scrim(s: &State) -> Option<El> {
    (s.settings_open || s.publish.open || s.site_settings.open).then(|| {
        rune_kit::scrim_tx("settings-scrim", |s: &mut State, tx| {
            state::pressed_outside(s, tx);
        })
        .preserve_focus_on_press(true)
        .wheel_scrolls("writing")
    })
}

/// Page pane notice when Hugo could not be downloaded or stopped, with a Retry button.
fn page_problem_view(problem: &str, retrying: bool, p: &Palette) -> El {
    let (title, detail) = if let Some((_, why)) = problem.split_once("not downloaded:") {
        ("Hugo not downloaded", draft::readable(why.trim()))
    } else if problem.contains("not downloaded") {
        ("Hugo not downloaded", String::new())
    } else {
        ("Page unavailable", draft::readable(problem))
    };
    let btn_label = if retrying { "Retrying…" } else { "Retry" };
    let mut btn = row()
        .key("hugo-retry")
        .h(BUTTON)
        .px(12.0)
        .center_y()
        .radius(6.0)
        .role("button")
        .label(btn_label)
        .border(1.0, p.line)
        .fill(if retrying { p.hover } else { p.pop })
        .child(text(btn_label).font(fonts::caption(400.0)).color(if retrying { p.ink3 } else { p.ink }));
    btn = if retrying {
        btn.disabled(true)
    } else {
        btn.cursor(Cursor::Pointer).on_press(|s: &mut State| {
            state::retry_hugo(s);
        })
    };
    let mut body = col()
        .key("page-problem")
        .max_w(320.0)
        .items_center()
        .gap(8.0)
        .child(text(title).key("page-problem-title").font(fonts::ui(400.0)).color(p.ink));
    if !detail.is_empty() {
        body = body.child(text(detail).key("page-problem-detail").font(fonts::caption(400.0)).color(p.ink2).wrap());
    }
    body = body.child(row().pt(4.0).child(btn));
    col().w_full().h_full().center().px(24.0).child(body)
}

/// First-run Jev key sheet shown over a site opened with no key.
fn key_sheet_view(s: &State, sheet: &state::KeySheet, p: &Palette) -> El {
    let kit = kit(p);
    let w = 520.0f32.min((s.width - 32.0).max(280.0));
    let x = ((s.width - w) * 0.5).max(16.0).round();
    let y = (TITLE + 150.0).min((s.height - 400.0).max(TITLE + 16.0));
    let mono_125 = rune::TextStyle { family: rune::Family::Mono, ..rune::TextStyle::new(12.5, 400.0) };

    let input = text_input(&sheet.edit, mono_125)
        .key("key-sheet-input")
        .label("Jev key")
        .single_line()
        .disabled(sheet.checking)
        .w_full()
        .color(p.ink)
        .caret(p.accent, p.accent.alpha(0.25))
        .placeholder("Jev key", p.ink3)
        .secure()
        .revealed(sheet.revealed)
        .on_edit(|s: &mut State| match &mut s.jev_key_sheet {
            Some(sh) => &mut sh.edit,
            None => &mut s.field,
        })
        .on_input_change(|s: &mut State, _| {
            if let Some(sh) = &mut s.jev_key_sheet {
                sh.error = None;
            }
        })
        .on_submit(|s: &mut State, tx| state::key_sheet_save(s, tx))
        .on_input_key(|s: &mut State, ev, tx| {
            if ev.key == rune::Key::Escape {
                state::key_sheet_later(s, tx);
                true
            } else {
                false
            }
        });
    let show_btn = chrome::icon_button("key-sheet-show", if sheet.revealed { "Hide key" } else { "Show key" }, &icons::EYE, sheet.revealed, p)
        .on_press(|s: &mut State| {
            if let Some(sh) = &mut s.jev_key_sheet {
                sh.revealed = !sh.revealed;
            }
        });
    let field_row = row()
        .w_full()
        .gap(8.0)
        .center_y()
        .child(
            row()
                .key("key-sheet-field")
                .grow(1.0)
                .min_w(0.0)
                .h(30.0)
                .px(10.0)
                .center_y()
                .radius(6.0)
                .fill(p.bg)
                .border(1.0, p.line)
                .child(input),
        )
        .child(show_btn);

    let get_btn = chrome::secondary("key-sheet-get", "Get a key", Some(&icons::EXTERNAL_LINK), p)
        .on_press(|_: &mut State, tx: &mut rune::Tx| {
            let _ = tx.open_url(settings::GET_KEY_URL);
        });
    let later_btn = chrome::secondary("key-sheet-later", "Later", None, p)
        .on_press(|s: &mut State, tx: &mut rune::Tx| state::key_sheet_later(s, tx));
    let can_save = !sheet.edit.text.trim().is_empty() && !sheet.checking;
    let save_label = if sheet.checking { "Checking…" } else { "Save" };
    let save_btn = chrome::primary("key-sheet-save", save_label, can_save, p);
    let save_btn = if can_save {
        save_btn.on_press(|s: &mut State, tx: &mut rune::Tx| state::key_sheet_save(s, tx))
    } else {
        save_btn.on_press(|_: &mut State| {})
    };

    let foot = row()
        .w_full()
        .gap(8.0)
        .center_y()
        .child(get_btn)
        .child(el().grow(1.0))
        .child(later_btn)
        .child(save_btn);

    let mut inner = col()
        .w_full()
        .padding(22.0)
        .gap(16.0)
        .child(text("Jev key").key("key-sheet-title").font(fonts::ui(400.0)).color(p.ink))
        .child(key_sheet_picture(p))
        .child(field_row);
    if let Some(err) = &sheet.error {
        inner = inner.child(text(err.clone()).key("key-sheet-error").font(fonts::caption(400.0)).color(p.fail));
    }
    inner = inner.child(foot);

    popover::raised(&kit, col().key("key-sheet").w_full().child(inner), 12.0)
        .fill(p.pop)
        .border(1.0, p.line)
        .absolute(x, y)
        .w(w)
        .transition(Transition::none())
        .on_press(|_: &mut State| {})
}

/// What the key is for, as a picture: a `:::` line in mono, an arrow, and the quote it becomes.
fn key_sheet_picture(p: &Palette) -> El {
    let mono = rune::TextStyle { family: rune::Family::Mono, ..rune::TextStyle::new(12.0, 400.0).lh(20.0) };
    let fence = |rest: &str| row()
        .child(text(":::").font(mono).color(p.ink3))
        .child(text(rest.to_string()).font(mono).color(p.ink));
    let source = col().grow(1.0).min_w(0.0)
        .child(fence(" a large"))
        .child(text("centered quote").font(mono).color(p.ink))
        .child(text("Said or written.").font(mono).color(p.ink).mt(6.0))
        .child(fence(""));
    let quote = rune::TextStyle { family: fonts::WRITING, ..rune::TextStyle::new(20.0, 400.0).lh(25.0) };
    let page = col().grow(1.0).min_w(0.0).py(16.0).px(10.0).radius(6.0).fill(p.bg).items_center().gap(8.0)
        .child(row()
            .child(text("\u{201c}").font(quote).color(p.accent))
            .child(text("Said or written.").font(quote).color(p.ink))
            .child(text("\u{201d}").font(quote).color(p.accent)))
        .child(text("quote size=large align=center").font(fonts::small(400.0)).color(p.ink3));
    row().key("key-sheet-picture").w_full().py(18.0).px(16.0).gap(8.0).center_y().radius(8.0).fill(p.pane).border(1.0, p.line)
        .child(source)
        .child(icon_el(&icons::ARROW_RIGHT, p.ink3))
        .child(page)
}

fn icon_el(glyph: &'static rune::Icon, color: rune::Color) -> El {
    row().w(28.0).justify_center().child(rune::icon(glyph, icons::PANEL).color(color))
}

/// A window whose every change lands in the frame that makes it: nothing fades, scales or
/// eases in or out. What slides (the drawer, the page) says so with `El::animated_changes`.
pub fn at_once(root: El) -> El {
    // A hover is Rune's own paint, resolved in the frame that draws it, and lands and goes at once.
    root.instant_changes().hover_motion_within(rune::Anim::INSTANT, rune::Anim::INSTANT)
}

/// One panel at `rect`; `back` names the panel it replaced, drawn as a first row that goes back.
pub(crate) fn panel_view(s: &State, p: &Panel, depth: usize, rect: [f32; 4], back: Option<&str>) -> El {
    let c = s.look.palette;
    let kit = kit(&c);
    // What stays put: the row back, and a list's field or heading.
    let mut fixed = col().w_full();
    if let Some(name) = back {
        fixed = fixed.child(
            row().key("panel-back").w_full().h(panel::ITEM).pl(6.0).pr(8.0).gap(4.0).center_y().radius(5.0)
                .cursor(Cursor::Pointer)
                .child(rune::icon(&icons::CHEVRON_LEFT, 14.0).color(c.ink2))
                .child(text(name.to_string()).font(fonts::ui(400.0)).color(c.ink2))
                .on_press(|s: &mut State, tx: &mut rune::Tx| look::back(s, tx)),
        );
    }
    if let Some(ch) = &p.chooser {
        let h = rect[3] - 2.0 * (panel::PAD + panel::BORDER) - panel::ITEM - panel::SEP;
        let body = col().w_full().h(rect[3] - 2.0 * (panel::PAD + panel::BORDER))
            .child(fixed)
            .child(row().w_full().h(panel::SEP).center_y().child(el().w_full().h(1.0).fill(c.line)))
            .child(chooser::view::<State>(ch, &c, &s.chooser_filter, h.max(0.0), draft::PREFIX));
        // A press on the chooser's padding or hairlines goes no further.
        return popover::raised(&kit, col().key(format!("panel-{depth}")).padding(panel::PAD).child(body), 8.0)
            .fill(c.pop)
            .border(panel::BORDER, c.line)
            .absolute(rect[0], rect[1])
            .w(rect[2])
            .h(rect[3])
            .transition(Transition::none())
            .preserve_focus_on_press(true)
            .on_press(|_: &mut State| {});
    }
    let lead = p.lead();
    let mut rows = col().w_full();
    for (i, r) in p.rows.iter().enumerate() {
        let drawn = row_view(s, p, depth, i, r);
        if i < lead {
            fixed = fixed.child(drawn);
        } else {
            rows = rows.child(drawn);
        }
    }
    let inner = rect[3] - 2.0 * (panel::PAD + panel::BORDER);
    // A list's rows scroll with a scroll bar that shows; a menu's only when the pane cuts it.
    let scroll = if p.list {
        scroll_bar(&kit, &format!("panel-{depth}-scroll"), popover::fit_scroll(rows)).w_full().shrink().min_h(0.0)
    } else {
        popover::fit_scroll(rows)
    };
    let body = col().w_full().h(inner).min_h(0.0).child(fixed).child(scroll);
    let mut panel_el = popover::raised(&kit, col().key(format!("panel-{depth}")).padding(panel::PAD).child(body), 8.0)
        .fill(c.pop)
        .border(panel::BORDER, c.line)
        .absolute(rect[0], rect[1])
        .w(rect[2])
        .h(rect[3])
        .transition(Transition::none());
    if p.id == toolbar::VIEW {
        // Swallow clicks on disabled stepper buttons, separators, and padding inside View so
        // they never fall through to `panel-scrim` and close the popover.
        panel_el = panel_el.preserve_focus_on_press(true).on_press(|_: &mut State| {});
    }
    panel_el
}

/// A paste into a panel's field: line breaks go on one line as single spaces (a field's own
/// single-line mode would drop them, joining the words on either side).
fn one_line_paste(s: &mut State, content: &rune::ClipboardContent, tx: &mut rune::Tx) -> bool {
    let raw = content.text();
    if !raw.contains(['\n', '\r']) {
        return false;
    }
    s.field.insert(&post::sanitize_single_line(raw));
    look::field_typed(s, tx);
    true
}

fn row_view(s: &State, p: &Panel, depth: usize, i: usize, r: &Row) -> El {
    let c = s.look.palette;
    let on = i == p.active && r.takes_focus();
    // Only the pointer moving takes a row: hover alone also changes under a still pointer when
    // a panel opens or scrolls beneath it.
    let hover = move |s: &mut State, _: rune::PointerEvent, tx: &mut rune::Tx| look::hovered(s, depth, i, tx);
    let key = r.id().map(|id| look::row_key(&p.id, id));
    let el = match r {
        Row::Item(item) => {
            let e = item_view(&c, item, depth, i)
                // A tip's rows leave the writing its caret, so the tip stays under its word.
                .preserve_focus_on_press(crate::inline::owns(&p.id))
                .fill(if on { c.hover } else { c.pop.alpha(0.0) })
                .on_pointer_move_local(hover)
                .on_press(move |s: &mut State, tx: &mut rune::Tx| look::pressed(s, depth, i, None, tx));
            return match &key {
                Some(k) => e.key(k.clone()),
                None => e,
            };
        }
        Row::Sep => row().w_full().h(panel::SEP).center_y().child(el().w_full().h(1.0).fill(c.line)),
        Row::Head { name, note } => row().w_full().h(panel::HEAD).items_end().pb(6.0).px(10.0).gap(8.0)
            .child(text(name.clone()).font(fonts::small(400.0)).color(c.ink2))
            .child(el().grow(1.0))
            .child(text(note.clone()).font(fonts::small(400.0)).color(c.ink2)),
        Row::Seg { label, choices, on: chosen, .. } => {
            let mut segs = row().grow(1.0).h(26.0).padding(2.0).gap(2.0).radius(6.0).fill(c.hover);
            for (n, choice) in choices.iter().enumerate() {
                let picked = n == *chosen;
                let key = format!("{}-{n}", key.clone().unwrap_or_default());
                segs = segs.child(
                    row().key(key).grow(1.0).h_full().justify_center().center_y().radius(4.0)
                        .fill(if picked { c.pop } else { c.pop.alpha(0.0) })
                        .border(1.0, if picked { c.line } else { c.line.alpha(0.0) })
                        .child(text(choice.clone()).font(fonts::caption(400.0)).color(if picked { c.ink } else { c.ink2 }))
                        .on_press(move |s: &mut State, tx: &mut rune::Tx| look::pressed(s, depth, i, Some(n), tx)),
                );
            }
            row().w_full().h(panel::SEG).pl(10.0).pr(6.0).gap(8.0).center_y().radius(5.0)
                .fill(if on { c.hover } else { c.pop.alpha(0.0) })
                .child(text(label.clone()).key(format!("seg-label-{i}")).font(fonts::caption(400.0)).color(c.ink2).w(56.0))
                .child(segs)
                .on_pointer_move_local(hover)
        }
        Row::Icons { choices, on: chosen, .. } => {
            let mut segs = row().grow(1.0).h(26.0).padding(2.0).gap(2.0).radius(6.0).fill(c.hover);
            for (n, choice) in choices.iter().enumerate() {
                let picked = n == *chosen;
                let ink = if picked { c.ink } else { c.ink2 };
                let mut seg = row().key(look::row_key(&p.id, &choice.id)).grow(1.0).h_full().gap(6.0).justify_center().center_y().radius(4.0)
                    .role("button")
                    .label(choice.name.clone())
                    .fill(if picked { c.pop } else { c.pop.alpha(0.0) })
                    .border(1.0, if picked { c.line } else { c.line.alpha(0.0) })
                    .cursor(Cursor::Pointer)
                    .on_press(move |s: &mut State, tx: &mut rune::Tx| look::pressed(s, depth, i, Some(n), tx));
                if let Some(ic) = toolbar::seg_icon(&choice.id) {
                    seg = seg.child(rune::icon(ic, crate::icons::PICKER).color(ink));
                }
                segs = segs.child(seg.child(text(choice.name.clone()).font(fonts::caption(400.0)).color(ink)));
            }
            // The keyboard's row is shaded, as a menu's is.
            row().w_full().h(panel::SEG).px(4.0).center_y().radius(5.0)
                .fill(if on { c.hover } else { c.pop.alpha(0.0) })
                .child(segs)
                .on_pointer_move_local(hover)
        }
        Row::Step { id, label, value, changed, can_dec, can_inc, .. } => {
            let base_key = key.clone().unwrap_or_else(|| format!("step-{i}"));
            // At an end the button stays where it is, dimmed, and takes no press.
            let button = |k: String, name: &str, glyph: &'static rune::Icon, can: bool, delta: i8| {
                // At an end it stays where it is, outlined in the hairline, dimmed.
                let mut b = row().key(k.clone()).w(26.0).h(26.0).radius(6.0).center()
                    .role("button")
                    .label(name.to_string())
                    .border(1.0, if can { c.line.alpha(0.0) } else { c.line })
                    .preserve_focus_on_press(true)
                    .child(rune::icon(glyph, icons::PICKER).color(if can { c.ink2 } else { c.ink3 }));
                b = if can {
                    b.cursor(Cursor::Pointer).on_press(move |s: &mut State, tx: &mut rune::Tx| look::step_pressed(s, depth, i, delta, tx))
                } else {
                    b.disabled(true).on_press(|_: &mut State| {})
                };
                tip::with::<State>(b, k, Tip::new(name))
            };
            let dec = button(format!("{base_key}-dec"), "Zoom out", &icons::MINUS, *can_dec, -1);
            let inc = button(format!("{base_key}-inc"), "Zoom in", &icons::PLUS, *can_inc, 1);
            let val = row().key(format!("{base_key}-val")).w(44.0).justify_center().center_y()
                .child(text(value.clone()).font(fonts::caption(400.0)).color(c.ink));
            // The reset shows only away from 100%; its room is kept so nothing moves.
            let reset = if *changed {
                let k = format!("{base_key}-reset");
                let b = row().key(k.clone()).w(26.0).h(26.0).radius(6.0).center()
                    .role("button")
                    .label("Actual size")
                    .cursor(Cursor::Pointer)
                    .preserve_focus_on_press(true)
                    .on_press(move |s: &mut State, tx: &mut rune::Tx| look::step_pressed(s, depth, i, 0, tx))
                    .child(rune::icon(&icons::ROTATE_CCW, icons::PICKER).color(c.ink2));
                tip::with::<State>(b, k, Tip::new("Actual size"))
            } else {
                el().w(26.0).h(26.0)
            };
            let mut r = row().w_full().h(panel::STEP).pl(10.0).pr(6.0).gap(8.0).center_y().radius(5.0)
                .fill(if on { c.hover } else { c.pop.alpha(0.0) });
            if let Some(ic) = toolbar::step_icon(id) {
                r = r.child(rune::icon(ic, icons::PICKER).color(c.ink2));
            }
            r.child(text(label.clone()).key(format!("step-label-{i}")).font(fonts::ui(400.0)).color(c.ink).grow(1.0))
                .child(row().gap(2.0).center_y().child(dec).child(val).child(inc).child(reset))
                .on_pointer_move_local(hover)
        }
        // A prompt: its words wrapped in a box as tall as they are, within `PROMPT_LINES`, the
        // same whether it has the keys or not.
        Row::Field { placeholder, value, prompt: true, .. } => {
            let live = depth + 1 == s.panels.len() && on;
            let line_h = fonts::ui(400.0).line_px();
            let lines = panel::prompt_lines(value, p.width);
            let inner = if live {
                let input = text_input(&s.field, fonts::ui(400.0))
                    .key("panel-field")
                    .label(placeholder.clone())
                    .w_full()
                    .color(c.ink)
                    .caret(c.accent, c.accent.alpha(0.25))
                    .placeholder(placeholder.clone(), c.ink3)
                    .reveal_caret_on_focus(true)
                    .on_edit(|s: &mut State| &mut s.field)
                    .on_input_paste(one_line_paste)
                    .on_input_change(|s: &mut State, tx| {
                        trace::say(|| format!("change prompt {:?}", s.field.text));
                        look::field_typed(s, tx);
                    })
                    .on_input_key(editor::field_key);
                col().key("panel-prompt-scroll").w_full().h(lines * line_h).min_h(0.0)
                    .scroll(ScrollSpec { stick_bottom: false }).instant_changes().child(input)
            } else {
                let shown = if value.is_empty() { (placeholder.clone(), c.ink3) } else { (value.clone(), c.ink) };
                col().w_full().h(lines * line_h).min_h(0.0)
                    .child(text(shown.0).font(fonts::ui(400.0)).color(shown.1).wrap())
            };
            let boxed = col().key(format!("panel-prompt-{depth}")).grow(1.0).min_w(0.0)
                .h(panel::prompt_box(value, p.width))
                .px(panel::PROMPT_PAD.0).py(panel::PROMPT_PAD.1)
                .radius(6.0).fill(c.pane).border(1.0, c.line).clip_rounded(6.0)
                .child(inner);
            let mut line = row().w_full().h(panel::prompt_height(value, p.width)).py(3.0).px(2.0);
            if depth + 1 == s.panels.len() {
                line = line.on_pointer_move_local(hover).on_press(move |s: &mut State, tx: &mut rune::Tx| look::pressed(s, depth, i, None, tx));
            }
            line.child(boxed)
        }
        Row::Field { id, label, placeholder, value, .. } if depth + 1 < s.panels.len() || !on => {
            // Not the one typed in (under a second panel, or another row has the focus): its
            // text, not a field.
            let is_date = p.id == post::PANEL && id == "date";
            let ink = if is_date && post::date_unread(s, value) { c.fail } else { c.ink };
            let shown = if value.is_empty() { (placeholder.clone(), c.ink3) } else { (value.clone(), ink) };
            let mut boxed = row().grow(1.0).h(30.0).px(9.0).center_y().radius(6.0).fill(c.pane).border(1.0, c.line)
                .child(text(shown.0).font(fonts::ui(400.0)).color(shown.1).truncate().shrink());
            if is_date {
                boxed = date_end(s, boxed.child(el().grow(1.0)), value);
            }
            let mut line = row().w_full().h(panel::FIELD).py(3.0).px(2.0).gap(8.0).center_y();
            if depth + 1 == s.panels.len() {
                line = line.on_pointer_move_local(hover).on_press(move |s: &mut State, tx: &mut rune::Tx| look::pressed(s, depth, i, None, tx));
            }
            if let Some(l) = label {
                line = line.pl(10.0).child(text(l.clone()).font(fonts::caption(400.0)).color(c.ink2).w(56.0));
            }
            line.child(boxed)
        }
        Row::Field { id, label, placeholder, .. } => {
            let ink = if p.id == post::PANEL && id == "date" && post::date_unread(s, &s.field.text) { c.fail } else { c.ink };
            let is_date = p.id == post::PANEL && id == "date";
            let input = text_input(&s.field, fonts::ui(400.0))
                .key("panel-field")
                .label(placeholder.clone())
                .grow(1.0)
                .min_w(0.0)
                .color(ink)
                .caret(c.accent, c.accent.alpha(0.25))
                .placeholder(placeholder.clone(), c.ink3)
                .on_edit(|s: &mut State| &mut s.field)
                .single_line()
                .on_input_paste(one_line_paste)
                .on_input_change(|s: &mut State, tx| {
                    trace::say(|| format!("change field  {:?}", s.field.text));
                    look::field_typed(s, tx);
                })
                .on_input_key(editor::field_key);
            let mut boxed = row().grow(1.0).h(30.0).px(9.0).center_y().radius(6.0).fill(c.pane).border(1.0, c.line).child(input);
            if is_date {
                boxed = date_end(s, boxed, &s.field.text);
            }
            let mut line = row().w_full().h(panel::FIELD).py(3.0).px(2.0).gap(8.0).center_y().on_pointer_move_local(hover)
                .on_press(move |s: &mut State, tx: &mut rune::Tx| look::pressed(s, depth, i, None, tx));
            if let Some(l) = label {
                line = line.pl(10.0).child(text(l.clone()).font(fonts::caption(400.0)).color(c.ink2).w(56.0));
            }
            line.child(boxed)
        }
        Row::Title(t) => row().w_full().h(panel::TITLE).items_end().px(10.0).pb(2.0)
            .child(text(t.clone()).font(fonts::ui(400.0)).color(c.ink).truncate().shrink()),
        Row::Text(t) => col().w_full().h(panel::text_height(t, p.width)).pt(4.0).px(10.0).pb(8.0)
            .child(text(t.clone()).font(fonts::caption(400.0)).color(c.ink2).wrap()),
        // Under a field: what is wrong, and its fix, indented to the field's left edge.
        Row::Warn { id, name, fix } => {
            let fix_btn = row().key(format!("warn-fix-{id}")).h(BUTTON).px(8.0).center_y().radius(5.0)
                .role("button")
                .label(fix.clone())
                .fill(if on { c.hover } else { c.pop.alpha(0.0) })
                .border(1.0, c.line)
                .cursor(Cursor::Pointer)
                .preserve_focus_on_press(true)
                .on_press(move |s: &mut State, tx: &mut rune::Tx| look::pressed(s, depth, i, None, tx))
                .child(text(fix.clone()).font(fonts::caption(400.0)).color(c.ink));
            col().w_full().h(panel::WARN).pt(2.0).pr(6.0).pb(6.0).pl(FIELD_LEFT).gap(4.0)
                .child(text(name.clone()).key(format!("warn-{id}")).font(fonts::caption(400.0)).color(c.fail))
                .child(row().child(fix_btn))
                .on_pointer_move_local(hover)
        }
    };
    match key {
        Some(k) => el.key(k),
        None => el,
    }
}

/// A labeled field's left edge inside its row: the row's 10-point inset, the 56-point label and
/// the 8-point gap.
const FIELD_LEFT: f32 = 74.0;

/// The Date field's end: what the text typed reads as, when it is not already written that way,
/// and the calendar that opens the month.
fn date_end(s: &State, boxed: El, typed: &str) -> El {
    let c = s.look.palette;
    let mut boxed = boxed.pr(4.0).gap(6.0);
    if let Some(iso) = post::parse_date(typed)
        && post::panel_date(&iso) != typed.trim()
        && let Some(read) = drawer::format_date(&iso, drawer::current_year())
    {
        boxed = boxed.child(text(read).key("date-read").font(fonts::caption(400.0)).color(c.ink2));
    }
    let open = s.date_picker.is_some();
    let b = row().key("date-pick").w(24.0).h(22.0).radius(4.0).center()
        .role("button")
        .label("Choose a date")
        .fill(if open { c.hover } else { c.pop.alpha(0.0) })
        .cursor(Cursor::Pointer)
        .preserve_focus_on_press(true)
        .on_press(|s: &mut State, tx: &mut rune::Tx| post::toggle_picker(s, tx))
        .child(rune::icon(&icons::CALENDAR, icons::PANEL).color(c.ink2));
    boxed.child(tip::with::<State>(b, "date-pick", Tip::new("Choose a date").key("Alt+Down")))
}

/// The Date field's month (the design's "Date: picker"): under the field, as wide as it, or over
/// it when the pane has no room below. Six weeks always, so it keeps its height.
fn date_picker_view(s: &State, pk: calendar::Picker, panel_rect: [f32; 4]) -> Option<El> {
    let c = s.look.palette;
    let kit = kit(&c);
    let p = s.panels.first()?;
    let at = p.rows.iter().position(|r| r.id() == Some("date"))?;
    let x = panel_rect[0] + panel::BORDER + panel::PAD + FIELD_LEFT + 1.0;
    let w = panel_rect[2] - (x - panel_rect[0]) - panel::BORDER - panel::PAD - 2.0;
    let top = panel_rect[1] + p.row_top(at);
    let h = date_picker::HEIGHT;
    let below = top + panel::FIELD;
    let y = if below + h <= s.pane[1] + s.pane[3] - panel::MARGIN { below } else { (top - h).max(s.pane[1] + panel::MARGIN) };
    let start = calendar::week_start();
    let chosen = s.post.details().and_then(|d| d.date.as_deref()).and_then(post::parse_date);
    let arrow = |key: &'static str, name: &'static str, cap: &'static str, ic: &'static rune::Icon, n: i32| {
        let b = row().key(key).w(24.0).h(24.0).radius(5.0).center()
            .role("button")
            .label(name)
            .cursor(Cursor::Pointer)
            .preserve_focus_on_press(true)
            .on_press(move |s: &mut State, tx: &mut rune::Tx| post::picker_month(s, n, tx))
            .child(rune::icon(ic, icons::PANEL).color(c.ink2));
        tip::with::<State>(b, key, Tip::new(name).key(cap))
    };
    let head = row().w_full().h(date_picker::HEAD).pl(6.0).pr(2.0).center_y()
        .child(text(pk.title()).key("date-month").font(fonts::ui(400.0)).color(c.ink).grow(1.0))
        .child(arrow("date-prev", "Previous month", "Page Up", &icons::CHEVRON_LEFT, -1))
        .child(arrow("date-next", "Next month", "Page Down", &icons::CHEVRON_RIGHT, 1));
    let mut letters = row().w_full().h(date_picker::DOW);
    for l in calendar::letters(start) {
        letters = letters.child(row().grow(1.0).h_full().center().child(text(l).font(fonts::caption(400.0)).color(c.ink2)));
    }
    let mut grid = col().w_full().gap(1.0);
    for week in calendar::cells(pk.year, pk.month, start).chunks(7) {
        let mut r = row().w_full().gap(1.0);
        for cell in week {
            let Some(d) = *cell else {
                r = r.child(el().grow(1.0).h(date_picker::DAY));
                continue;
            };
            let iso = calendar::iso(pk.year, pk.month, d);
            let is_chosen = chosen.as_deref() == Some(iso.as_str());
            // The chosen day in ink, its numeral in the pane's color; never the accent.
            let (fill, ink) = if is_chosen {
                (c.ink, c.pane)
            } else if d == pk.day {
                (c.hover, c.ink)
            } else {
                (c.pop.alpha(0.0), c.ink)
            };
            r = r.child(
                row().key(format!("date-day-{d}")).grow(1.0).h(date_picker::DAY).radius(5.0).center()
                    .role("button")
                    .label(iso.clone())
                    .fill(fill)
                    .cursor(Cursor::Pointer)
                    .preserve_focus_on_press(true)
                    .on_pointer_move_local(move |s: &mut State, _, tx| post::picker_hover(s, d, tx))
                    .on_press(move |s: &mut State, tx: &mut rune::Tx| post::pick_day(s, &iso, tx))
                    .child(text(d.to_string()).key(format!("date-day-{d}-n")).font(fonts::caption(400.0)).color(ink)),
            );
        }
        grid = grid.child(r);
    }
    let body = col().w_full().pt(4.0).px(6.0).pb(6.0).child(head).child(letters).child(grid);
    Some(
        popover::raised(&kit, col().key("date-picker").child(body), 8.0)
            .fill(c.pop)
            .border(panel::BORDER, c.line)
            .absolute(x, y)
            .w(w)
            .h(h)
            .transition(Transition::none())
            // A press on its padding stays in it, never reaching the scrim under it.
            .preserve_focus_on_press(true)
            .on_press(|_: &mut State| {}),
    )
}

/// The Date field's month's sizes, in points.
pub mod date_picker {
    pub const HEAD: f32 = 28.0;
    pub const DOW: f32 = 22.0;
    pub const DAY: f32 = 26.0;
    /// Padding, the head, the weekdays, six weeks with their 1-point gaps, and the border.
    pub const HEIGHT: f32 = 4.0 + HEAD + DOW + 6.0 * DAY + 5.0 + 6.0 + 2.0;
}

/// An item's row: its label, then any note, chip, check and "more" mark. Its key acts but is
/// not drawn (David, 2026-11-29).
fn item_view(c: &Palette, item: &Item, depth: usize, i: usize) -> El {
    let mut r = row().w_full().h(panel::ITEM).pl(10.0).pr(8.0).gap(8.0).center_y().radius(5.0);
    if let Some(ic) = item.icon.and_then(icons::named) {
        r = r.child(rune::icon(ic, icons::PANEL).color(if item.off { c.ink3 } else { c.ink2 }));
    }
    let r = r
        .child(text(item.label.clone()).font(fonts::ui(400.0)).color(if item.off { c.ink3 } else if item.danger { c.fail } else { c.ink }));
    let mut r = r.child(el().grow(1.0));
    if let Some(n) = &item.note {
        r = r.child(text(n.clone()).font(fonts::caption(400.0)).color(if item.quiet { c.ink3 } else { c.ink2 }).truncate().shrink());
    }
    if let Some(note) = &item.note_of {
        // The drafter: its mark, its model and its effort's bars; pressed, the chooser.
        let mark = match &note.mark {
            draft::NoteMark::StandIn => marks::stand_in(),
            draft::NoteMark::Tool(t) => marks::of(t),
        };
        let mut b = row().key(format!("chip-{depth}-{i}")).h(22.0).px(6.0).gap(6.0).center_y().radius(4.0).fill(c.hover).shrink().min_w(0.0)
            .role("button")
            .label(note.name.clone())
            .cursor(Cursor::Pointer)
            .on_press(move |s: &mut State, tx: &mut rune::Tx| look::chip_pressed(s, depth, i, tx))
            .child(rune::icon(mark, draft::NOTE_MARK).color(c.ink2))
            .child(text(note.name.clone()).key(format!("chip-name-{depth}-{i}")).font(fonts::small(400.0)).color(c.ink2).truncate().shrink());
        if let Some(bars) = &note.bars {
            b = b.child(chooser::meter(c, bars, chooser::Size::Row).key(format!("chip-meter-{depth}-{i}")));
        }
        r = r.child(b.child(rune::icon(&icons::SLIDERS_HORIZONTAL, draft::NOTE_MARK).color(c.ink2)));
    } else if let Some(chip) = &item.chip {
        let b = row().key(format!("chip-{depth}-{i}")).radius(4.0).fill(c.hover)
            .role("button")
            .label(chip.clone())
            .cursor(Cursor::Pointer)
            .on_press(move |s: &mut State, tx: &mut rune::Tx| look::chip_pressed(s, depth, i, tx));
        r = r.child(match item.chip_icon.and_then(icons::named) {
            // 24 by 22 around a 16-point icon: it sits on whole points.
            Some(ic) => tip::with::<State>(
                b.w(24.0).h(22.0).center().child(rune::icon(ic, icons::PANEL).color(c.ink2)),
                format!("chip-{depth}-{i}"),
                Tip::new(chip.clone()).side(rune::Side::Left),
            ),
            None => b.px(6.0).py(3.0).child(text(chip.clone()).font(fonts::small(400.0)).color(c.ink2)),
        });
    }
    if item.check {
        r = r.child(text("✓").font(fonts::caption(400.0)).color(c.ink));
    }
    if item.more {
        r = r.child(text("›").font(fonts::ui(400.0)).color(c.ink2));
    }
    r
}

/// The gutter indicator left of a draft or alter line: a loader icon while drafting or altering,
/// a dashed `ink3` bar before a draft, solid `accent` when ready, solid `fail` when failed.
fn draft_edge(line: u32, status: &draft::Status, p: &Palette, x: f32, y: f32, h: f32) -> El {
    let color = draft::mark_color(status, p);
    let top = y + 3.0;
    let bar_h = (h - 6.0).max(4.0);
    let key = format!("draft-edge-{line}");
    match status {
        draft::Status::Drafting { .. } | draft::Status::Altering { .. } => {
            col().key(key).absolute((x - 5.0).max(2.0), y).h(h).justify_center()
                .child(
                    rune::icon(&icons::LOADER_CIRCLE, icons::LINE_STATUS)
                        .key(format!("draft-edge-spin-{line}"))
                        .color(color)
                        .looping(rune::LoopSpec::rotation(1.0)),
                )
        }
        draft::Status::None { .. } => {
            let n = ((bar_h + 3.0) / 8.0).floor().max(1.0) as usize;
            let mut c = col().key(key).absolute(x, top).w(2.0).h(bar_h).gap(3.0).justify_center();
            for i in 0..n {
                c = c.child(el().key(format!("dash-{i}")).w(2.0).h(5.0).radius(1.0).fill(color));
            }
            c
        }
        draft::Status::Ready { .. } | draft::Status::AlterReady | draft::Status::Failed { .. } | draft::Status::AlterFailed { .. } => {
            el().key(key).absolute(x, top).w(2.0).h(bar_h).radius(1.0).fill(color)
        }
    }
}

/// A ghost button at a draft's line: 24 high, its word in 12 `ink2`, filled on hover.
const LINE_BUTTON_PAD: f32 = 8.0;
const LINE_GAP: f32 = 6.0;

/// A `new:` line's status at its right end, as the design's `Inline-Draft` draws it: the state's
/// words (with its icon) and its actions as ghost buttons. Its width, for whether it fits.
fn line_status(s: &State, line: u32, st: &draft::Status, p: &Palette) -> (El, f32) {
    let label = draft::mark_label(st, s.now_ms);
    let glyph: Option<(&'static rune::Icon, rune::Color)> = match st {
        draft::Status::Drafting { .. } => Some((&icons::LOADER_CIRCLE, p.ink2)),
        draft::Status::Failed { .. } | draft::Status::AlterFailed { .. } => Some((&icons::CIRCLE_ALERT, p.fail)),
        _ => None,
    };
    let color = match st {
        draft::Status::None { no_tool: true, .. } => p.fail,
        draft::Status::Ready { .. } | draft::Status::AlterReady => p.accent,
        _ => p.ink2,
    };
    let icon_w = icons::LINE_STATUS + 5.0;
    let mut r = row().key(format!("draft-label-{line}")).gap(LINE_GAP).center_y();
    let mut w = 0.0;
    let mut parts = 0;
    if !label.is_empty() {
        let mut words = row().gap(5.0).center_y();
        if let Some((g, c)) = glyph {
            let mut icon = rune::icon(g, icons::LINE_STATUS).color(c);
            if matches!(st, draft::Status::Drafting { .. }) {
                icon = icon.key(format!("draft-label-spin-{line}")).looping(rune::LoopSpec::rotation(1.0));
            }
            words = words.child(icon);
            w += icon_w;
        }
        w += draft::caption_width(&label);
        r = r.child(words.child(text(label).font(fonts::caption(400.0)).color(color)));
        parts += 1;
    }
    let ids = if matches!(st, draft::Status::None { no_tool: true, .. }) { &[][..] } else { draft::actions(st) };
    for id in ids {
        let Some((word, _)) = draft::action(id) else { continue };
        let id: &'static str = id;
        if id == "more" {
            r = r.child(
                crate::chrome::icon_button(&format!("draft-line-{line}-more"), &word, &icons::ELLIPSIS, false, p)
                    .hover_fill(p.hover)
                    .on_press(move |s: &mut State, tx: &mut rune::Tx| draft::line_pressed(s, line, "more", tx)),
            );
            w += crate::chrome::ICON_BUTTON;
            parts += 1;
            continue;
        }
        let mut b = row().key(format!("draft-line-{line}-{id}")).h(24.0).px(LINE_BUTTON_PAD).gap(5.0).center_y().radius(5.0)
            .role("button")
            .label(word.clone())
            .fill(p.hover.alpha(0.0))
            .hover_fill(p.hover)
            .cursor(Cursor::Pointer)
            .preserve_focus_on_press(true)
            .on_press(move |s: &mut State, tx: &mut rune::Tx| draft::line_pressed(s, line, id, tx));
        w += 2.0 * LINE_BUTTON_PAD + draft::caption_width(&word);
        if id == "build" {
            b = b.child(rune::icon(&icons::PENCIL_LINE, icons::LINE_STATUS).color(p.ink2));
            w += icon_w;
        }
        r = r.child(b.child(text(word).font(fonts::caption(400.0)).color(p.ink2)));
        parts += 1;
    }
    w += LINE_GAP * (parts as f32 - 1.0).max(0.0);
    (r, w.ceil())
}

/// The line under the writing: a label in the state's color, one fact, and zero, one, or two
/// actions (with optional keys), for a failed save, disk conflict, stopped page, caret's `new:`
/// line, or what just happened. Not drawn when there is nothing to say.
fn status(s: &State) -> Option<El> {
    let p = s.look.palette;
    let said = draft::line(s)?;
    let color = match said.tone {
        draft::Tone::Dim => p.ink2,
        draft::Tone::Ink => p.ink,
        draft::Tone::Accent => p.accent,
        draft::Tone::Warn => p.fail,
    };
    let label_el = {
        let t = text(said.label).key("status-label").font(fonts::caption(400.0)).color(color);
        if said.fact.is_empty() { t.shrink().truncate() } else { t }
    };
    let mut line = row().key("status").w_full().h(STATUS).gap(10.0).center_y().pl(20.0).pr(12.0)
        .fill(p.pane).border_sides([1.0, 0.0, 0.0, 0.0], p.line);
    // A figure's picture being altered: the loader before its clock.
    if draft::caret_altering(s).is_some() {
        line = line.child(
            rune::icon(&icons::LOADER_CIRCLE, icons::STATUS)
                .color(color)
                .key("status-altering")
                .looping(rune::LoopSpec::rotation(1.0)),
        );
    }
    let mut line = line
        .child(label_el)
        .child(text(said.fact).key("status-words").font(fonts::caption(400.0)).color(p.ink2).shrink().truncate())
        .child(el().grow(1.0));
    if !said.actions.is_empty() {
        // Stop, Retry, Reload and Keep are icons; every action's name and key are in its tip,
        // to its left inside the strip (above it would be under the page).
        let mut actions = row().gap(6.0).center_y();
        for (i, (name, key)) in said.actions.into_iter().enumerate() {
            let elem_key = if i == 0 { "status-action".to_string() } else { format!("status-action-{i}") };
            // A draft's actions are its words, as secondary buttons (`Reroll`, `Keep`).
            if said.words {
                let b = if key.is_none() && Some(name.as_str()) == draft::action("more").map(|(w, _)| w).as_deref() {
                    crate::chrome::icon_button(&elem_key, &name, &crate::icons::ELLIPSIS, false, &p).hover_fill(p.hover)
                } else {
                    crate::chrome::secondary(&elem_key, &name, None, &p)
                };
                actions = actions.child(b.on_press(move |s: &mut State, tx: &mut rune::Tx| draft::status_pressed(s, i, tx)));
                continue;
            }
            let mut btn = row().key(elem_key.clone()).gap(6.0).center_y().radius(5.0)
                .role("button")
                .label(name.clone())
                .border(1.0, p.line)
                .cursor(Cursor::Pointer)
                .preserve_focus_on_press(true)
                .on_press(move |s: &mut State, tx: &mut rune::Tx| draft::status_pressed(s, i, tx));
            let t = Tip::new(name.clone()).key_opt(key.as_ref().map(panel::Chord::label)).side(rune::Side::Left);
            btn = match draft::status_icon(&name) {
                Some(ic) => btn.w(28.0).h(24.0).justify_center().child(rune::icon(ic, crate::icons::STATUS).color(p.ink)),
                None => btn.h(BUTTON).px(8.0).child(text(name).font(fonts::caption(400.0)).color(p.ink)),
            };
            actions = actions.child(tip::with::<State>(btn, elem_key, t));
        }
        line = line.child(actions);
    }
    Some(line)
}

/// The status line spans the window under both panes (page-only view with a warning).
fn wide_status(s: &State) -> bool {
    s.split <= 0.0 && draft::wide_status(s)
}

/// The Vim shelf shows under the writing: Vim on and the writing field in the column.
fn shelf_shows(s: &State) -> bool {
    s.vim_on && !s.rubric.open && s.rubric.links_from.is_none()
}

/// The bottom of the writing's view, in window points: the pane's bottom above the status line
/// and the Vim shelf when they show in it. Nothing drawn over the writing goes below it.
fn writing_bottom(s: &State) -> f32 {
    let pane_bottom = if s.pane[3] > 0.0 { s.pane[1] + s.pane[3] } else { s.height };
    let status = if !wide_status(s) && draft::line(s).is_some() { STATUS } else { 0.0 };
    let shelf = if shelf_shows(s) { SHELF } else { 0.0 };
    pane_bottom - status - shelf
}

/// The Vim shelf: the mode's word at its left, the command typed so far at its right.
fn vim_shelf(s: &State) -> El {
    let p = s.look.palette;
    let mut shelf = row().key("vim-shelf").w_full().h(SHELF).px(band::PAD).center_y()
        .fill(p.ground)
        .border_sides([1.0, 0.0, 0.0, 0.0], p.line)
        .pt(1.0)
        .transition(Transition::none())
        .instant_changes()
        .child(text(s.vim.mode.word()).key("vim-mode").font(fonts::ui(400.0)).color(p.ink2));
    let pending = s.vim.pending();
    if !pending.is_empty() {
        shelf = shelf.child(el().grow(1.0)).child(text(pending).key("vim-pending").font(fonts::ui(400.0)).color(p.ink3));
    }
    shelf
}

/// Vim outside Insert with the writing focused: the caret is a block.
fn vim_block(s: &State) -> bool {
    state::vim_command(s) && s.edit.focused
}

/// The writing's spans, and with Vim outside Insert the block over the character under the
/// caret: `accent` behind it, the glyph in `on`. A line's end has no character; `view` draws
/// that block (`vim-block`).
fn writing_spans(s: &State) -> Vec<rune::text::Span> {
    let mut spans = s.spans.clone();
    if vim_block(s) {
        let p = s.look.palette;
        let at = s.vim.block_at(&s.edit);
        if let Some(c) = s.edit.text[at..].chars().next().filter(|&c| c != '\n') {
            spans.push(rune::text::Span::new(at, at + c.len_utf8()).color(p.on).bg(p.accent, 0.0));
        }
    }
    spans
}

fn writing(s: &State, show_status: bool) -> El {
    let p = s.look.palette;
    let z = s.writing_scale();
    let block = vim_block(s);
    let field = text_input(&s.edit, fonts::writing_at(z))
        .key("editor")
        .on_layout_tx(|s: &mut State, rect, tx| state::editor_laid_out(s, rect, tx))
        .label("Writing")
        // Until a page is open there is nothing to save writing into; under the theme picker or
        // key sheet it takes no keys.
        .disabled(s.waiting_for_page || s.site_theme.open || s.rubric.open || s.parts.open || s.jev_key_sheet.is_some())
        .w_full()
        .color(p.ink)
        // Outside Insert the caret is the block, and nothing types: no keys, no input method, no paste.
        .caret(if block { p.accent.alpha(0.0) } else { p.accent }, p.accent.alpha(0.25))
        .read_only(state::vim_command(s))
        .reveal_caret_on_focus(true)
        .spans(writing_spans(s))
        .on_edit(|s: &mut State| &mut s.edit)
        // Return types a newline; without this it goes to the default button. A submit is not
        // reported as a change, so it records its own.
        .on_submit(|s: &mut State, tx| {
            s.edit.insert("\n");
            state::changed(s);
            state::schedule_save(s, tx);
            state::sync_draft_boxes(s, tx);
        })
        .on_input_change(|s: &mut State, tx| {
            // Typed on a field row of a panel: the field's.
            trace::say(|| format!("change editor len {} caret {:?} held {}", s.edit.text.len(), s.edit.range(), s.held.is_some()));
            if !look::typed_on_field(s, tx) {
                state::changed(s);
                state::schedule_save(s, tx);
                state::sync_draft_boxes(s, tx);
            }
        })
        .on_secondary_press(|_: &mut State, p, tx| {
            tx.text_offset_at("editor", p.x, p.y, |s: &mut State, at, tx| {
                if let Some(byte) = at {
                    state::secondary_press(s, byte, tx);
                }
            });
        })
        .on_input_key(editor::key);
    let mut column = col().w_full().max_w(column_width(z));
    if s.post.is_managed() {
        let title_field = text_input(&s.title_edit, fonts::title_at(z))
            .key("post-title")
            .label("Title")
            .disabled(s.waiting_for_page || s.site_theme.open || s.jev_key_sheet.is_some())
            .w_full()
            .color(p.ink)
            .caret(p.accent, p.accent.alpha(0.25))
            .placeholder("Title", p.ink3)
            .reveal_caret_on_focus(true)
            .on_edit(|s: &mut State| &mut s.title_edit)
            .on_submit(|s: &mut State, tx| {
                s.edit.set_caret(0);
                tx.focus("editor", false);
                state::moved(s);
            })
            .on_input_paste(|s: &mut State, content, tx| {
                let raw = content.text();
                if raw.contains(['\n', '\r']) {
                    let clean = post::sanitize_single_line(raw);
                    s.title_edit.insert(&clean);
                    state::title_changed(s, tx);
                    true
                } else {
                    false
                }
            })
            .on_input_change(|s: &mut State, tx| {
                state::title_changed(s, tx);
            })
            .on_input_key(editor::title_key);
        let facts = post::quiet_text(s).unwrap_or_default();
        let has_facts = !facts.is_empty();
        let shown = if has_facts { facts } else { "Post details".into() };
        let quiet_bg = if s.quiet_hover || post::open(s) { p.hover } else { p.pane.alpha(0.0) };
        let quiet_btn = row()
            .key("post-quiet")
            .px(6.0)
            .py(3.0)
            .radius(5.0)
            .fill(quiet_bg)
            .cursor(Cursor::Pointer)
            .preserve_focus_on_press(true)
            .on_hover_change(|s: &mut State, on, tx| {
                tx.color_motion(Spring::NONE);
                s.quiet_hover = on;
            })
            .on_layout_tx(|s: &mut State, rect, tx| {
                s.quiet_rect = rect;
                if !post::open(s) {
                    tx.live_only();
                }
            })
            .on_press(|s: &mut State, tx: &mut rune::Tx| {
                post::toggle(s, tx);
            })
            .role("button")
            .label("Post details")
            .child(text(shown).key("post-quiet-text").font(fonts::quiet_at(z)).color(if has_facts { p.ink2 } else { p.ink3 }));
        let quiet_btn = tip::with::<State>(quiet_btn, "post-quiet", Tip::new("Post details").key(toolbar::chord(toolbar::Shortcut::PostDetails).label()));
        column = column
            .child(col().w_full().px(PAD).pb(6.0 * z).child(title_field))
            .child(row().w_full().px(PAD - 6.0).pb(22.0 * z).child(quiet_btn))
            .child(col().w_full().px(PAD).child(field));
    } else if crate::rubric::is_doc(s) {
        // Rubric: its head, then the text, or List or the header's links in its place.
        if s.rubric.links_from.is_some() {
            column = column.child(col().w_full().px(PAD).child(crate::rubric::links_view(s)));
        } else {
            column = column.child(col().w_full().px(PAD).pb(22.0 * z).child(crate::rubric::head(s)));
            column = if s.rubric.open {
                column.child(col().w_full().px(PAD - 4.0).child(crate::rubric::list_view(s)))
            } else {
                column.child(col().w_full().px(PAD).child(field))
            };
        }
    } else if let Some(b) = s.post.block() {
        // A block of rubric.md: the part's name over its writing, as a title is, and no details.
        column = column
            .child(col().w_full().px(PAD).pb(22.0 * z).child(text(b.label.clone()).key("block-title").font(fonts::title_at(z)).color(p.ink)))
            .child(col().w_full().px(PAD).child(field));
    } else {
        column = column.child(col().w_full().px(PAD).child(field));
    }
    // The scroll's own height: the pane less the shelf and status line under it, so a short
    // post does not scroll.
    let status_line = if show_status { status(s) } else { None };
    let below = if status_line.is_some() { STATUS } else { 0.0 } + if shelf_shows(s) { SHELF } else { 0.0 };
    let inner_h = (s.pane[3].max((s.height - TITLE).max(0.0)) - below).max(0.0);
    let inner = col().key("writing-body").grow(1.0).min_w(0.0).min_h(inner_h).items_center().pt(TOP).pb(48.0)
        // A click in the margins places the caret where a click on that line's text would; only
        // below the last line does it go to the end. A background press: the column is no button.
        .on_background_press(|s: &mut State, tx: &mut rune::Tx| {
            if s.waiting_for_page || s.rubric.open {
                return;
            }
            let end = s.edit.text.len();
            let Some(p) = tx.press_point() else {
                s.edit.set_caret(end);
                tx.focus("editor", false);
                state::moved(s);
                return;
            };
            let below = std::rc::Rc::new(std::cell::Cell::new(false));
            let seen = below.clone();
            tx.text_line("editor", end, move |_: &mut State, line, _| {
                seen.set(line.is_some_and(|l| p.window_y >= l.rect[1] + l.rect[3]));
            });
            tx.text_offset_at("editor", p.window_x, p.window_y, move |s: &mut State, at, tx| {
                let end = s.edit.text.len();
                s.edit.set_caret(if below.get() { end } else { at.unwrap_or(end) });
                tx.focus("editor", false);
                state::moved(s);
            });
        })
        .child(column);
    let scroll = col().key("writing").w_full().grow(1.0).min_h(0.0).fill(p.pane).scroll(ScrollSpec { stick_bottom: false })
        .child(row().w_full().min_h(inner_h).px(toolbar::EDGE).child(inner));
    let mut pane = col().key("writing-pane").h_full().fill(p.pane)
        .on_layout(|s: &mut State, rect| s.pane = rect)
        .child(scroll);
    // Under the writing, top to bottom: the Vim shelf, then the status line.
    if shelf_shows(s) {
        pane = pane.child(vim_shelf(s));
    }
    if let Some(line) = status_line {
        pane = pane.child(line.on_mount(|s: &mut State, tx| state::status_shown(tx, s.edit.range().1)));
    }
    // The theme picker takes the pane's place over the writing, which stays as it was under it.
    // In page-only view it is a column of the window's instead.
    if s.site_theme.open && !site_theme::in_column(s) {
        pane = pane.child(site_theme::view(s));
    } else if s.parts.open && !crate::parts::in_column(s) {
        pane = pane.child(crate::parts::view(s));
    }
    pane
}

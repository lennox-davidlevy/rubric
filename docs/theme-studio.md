# Theme studio: custom and URL-inspired themes

Written 2026-12-05 as a design note for after roadmap step 8 (Package for Linux). Not started.

Two features that share one engine and one UI:

1. **Create a theme** from scratch (or from an existing theme/archetype) and refine it part by part.
2. **Inspire from a website:** point Rubric at a URL to generate an original theme inspired by its look (the way `schematic` drew on `makingsoftware.com`), then refine it in the same studio.

Both must feel fast, stay light on tokens/harness calls, and produce themes that pass `src/theme.ts` (`check()` and `lint()`) on the first try.

## First pass: local math + one zero-tool call

Never run an open-ended tool-calling agent loop (reading `base.css`, scraping raw CSS, retrying contrast failures) for a first pass. Split deterministic work from creative work:

| Stage | Runs where | Target speed & cost | Work |
|---|---|---|---|
| **1. Seed / Extract** | Local TS/JS | ~0 ms (custom) / ~1.5 s (URL) | **Custom:** live mixer (archetype + seed colors + vendored font pairing + scale sliders). **URL:** one headless page load extracts a ~1 KB **Style DNA JSON** (computed colors by role, body/h1 sizes, measure, radii, border/rule styles, header/sidebar geometry) + **1 downscaled screenshot** (~80 KB). |
| **2. Contrast & Fonts** | Deterministic solver in `src/theme.ts` | < 5 ms, 0 tokens | Auto-nudges seed colors in Lab/LCH so `TEXT_PAIRS` (>= 4.5 AA) and `APART` pass on the first try; snaps extracted font classes to Rubric's **vendored pairings** (zero font downloads, zero license risk); computes `scale.yaml` from measured ratios and widths. |
| **3. Initial Skin** | Single-shot LLM call, no tools (`fast` mode) | ~5–12 s, ~4k tokens | Inputs: Style DNA or writer prompt + optional screenshot + a fixed ~2 KB Rubric skin cheat-sheet (part classes, `:where(.flow, .prose) > …` prose scoping, allowed slots). Outputs refined palette seed, pairing/scale tweaks, and initial per-part skin CSS in one response. |
| **4. Verify** | Local `check()` + `lint()` | ~20 ms | Validates slots and bare selectors; 1 targeted repair turn only if `lint()` reports an error. |

For URL inspiration: never copy target HTML, CSS, fonts, or assets — only measured proportions and visual feel expressed through Rubric's slots.

## Part-by-part studio: Keep, Reroll, and Reroll with note

After the first pass, Rubric renders the catalog preview in the new theme. Each part card offers **Keep**, **Reroll**, and **Reroll with note…** (free-text comment box), mirroring Rubric's part-drafting flow.

How to keep every reroll fast (~2–4 s, ~2k tokens) instead of heavy:

- **Tier the catalog:** lead with the **8–10 signature parts** that define a theme's identity (`header`, `hero`, prose, `quote`, `callout`, `cards`, `buttons`, `table`, `footer`). The remaining parts inherit slots automatically and live under an expandable **More parts** list, styled only when the writer opens one.
- **Per-part CSS slices:** store a custom theme's skin as small per-part slices (15–40 lines each, concatenated into one skin sheet on build). Rerolling `cards` sends only: palette/pairing/scale summary + `cards`'s markup/classes + its current slice + the writer's note + the coherence anchor. Single-shot call, zero tool loop, locally linted, hot-swapped straight into the live web view.
- **Coherence anchor:** each time the writer clicks **Keep** on a part, update a 2–3 line design summary (corners, rules, shadows, label treatment, alignment) passed to later rerolls so parts stay visually cohesive.
- **Instant stepping on bare Reroll:** on a first pass or bare Reroll (no comment), request **3 distinct CSS takes in one call** (~4 s total) so cycling takes is instant (0 ms). Fire a new single-shot call only when the writer adds a comment or asks for more takes.
- **Harness escalation only for markup:** 95% of theme customization is CSS-only (single-shot `fast` calls). Escalate to a tool-using coding harness only if a comment explicitly asks for HTML structure changes (a skin-specific part override).

## Storage & contract

Custom themes output the exact same pieces Rubric already validates and builds (`palette`, `pairing`, `scale`, `skin`), kept site-local alongside `parts/` (or promotable to the catalog on explicit keep, the same way drafted parts work).

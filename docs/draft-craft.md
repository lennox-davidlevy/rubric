# Draft craft: golden examples, dynamic routing, and structural spec

Written 2026-12-03. Rubric's `::: new:` drafter (`src/server/draft.ts`) currently injects the same 4 static examples (`steps`, `clipped-note`, `rain-window`, `tide-chart`) into every `brief.md`, while `TRAITS` in `src/core/questions.ts` is logged to `drafts.jsonl` without deciding anything yet.

A drafter—especially in fast single-turn mode—draws at the level of what it is shown. This plan upgrades drafting across **both** remote Jev and the local decision model (`src/local-decider.ts`) through the shared `src/core/questions.ts` contract.

## 1. Golden craft example library (`catalogs/universal/examples/`)

Build a curated library of **10 high-craft, kept examples** (HTML + CSS + inline SVG only—no `<script>`, slots only, dark-mode safe, 360px responsive, `--u` unit scaling, `prefers-reduced-motion`). **Every golden example should model 1–2 genuine domain settings in `part.yaml`** (never duplicating universal `look` settings `shadow`/`border`/`corners`/`text`, always useful writer-facing props like `tilt`, `pace`, `density`, `style`, `align`, `size`) so drafters consistently ship tunable parts rather than rigid one-offs. Each teaches one distinct craft and engineering pattern:

| # | Archetype | Example | Pattern taught |
|---|---|---|---|
| 1 | Tactile object / paper | `clipped-note` *(existing, keep/polish)* | Physical sheet standing off the page, `look-surface`, inline SVG fastener, `tilt` setting |
| 2 | Ambient CSS motion | `rain-window` *(existing, keep/polish)* | Moving atmospheric scene in CSS alone, template arithmetic, `--u` scaling, `prefers-reduced-motion` |
| 3 | Data / numeric visual | `tide-chart` *(existing, keep/polish)* | `rubric/sections.html` `###` items with CSS custom properties driving visual height/proportion |
| 4 | Structured sequence | `steps` *(catalog)* | Clean multi-item `###` layout via `rubric/sections.html` + matching `body` starter |
| 5 | Editorial typography | *(new — e.g. `editorial-pull`)* | Pure typographic craft (ornamental rules, asymmetric rhythm, oversized mark) with zero card chrome |
| 6 | Marginalia / gloss | *(new — e.g. `margin-gloss`)* | Compact side/annotated note with hanging marker, quiet hierarchy, no heavy box |
| 7 | Photo / frame treatment | *(new — e.g. `polaroid-strip`)* | Physical photo/gallery presentation over `.inner` Markdown images, `look-surface`, caption strip |
| 8 | CSS-only interactive | *(new — e.g. `tab-folio` or `flip-card`)* | Real interactive state (tabs, flip/reveal, or `<details>` drawer) using pure HTML/CSS (`:checked` / `<details>`) with zero `<script>` |
| 9 | Self-contained ornament | *(new — e.g. `chapter-mark`)* | `empty: true` divider/ornament using inline SVG + `--u` scaling, zero body expected |
| 10 | Atmospheric dark band | *(new — e.g. `night-plate`)* | High-contrast framed band demonstrating proper `dark-*` slot usage while preserving legibility |

*(Optional #11: a high-craft frame stand-in example such as an editorial `header` showing `KEEP` slots and `place: site` / `for:` cleanly for `rubric.md` drafts.)*

Every new example must pass Rubric's CSS/HTML lint, render cleanly across light and dark themes (e.g. Paper, Ink, Editorial, Terminal), and be visually verified before joining `examples/`.

## 2. Dynamic example routing (works with both Jev and local model)

- Expand `TRAITS` in `src/core/questions.ts` from the current 6 traits (`moves`, `surface`, `list`, `amount`, `picture`, `abstract`) to cover the full example library (adding `interactive`, `typographic`, `ornament`, `band`).
- Map each example in `src/server/draft.ts` to its matching traits and inject only the **top 2–3 best-matching examples** into `brief.md` instead of all examples statically.
- Fallback: when `traits` is unavailable (`--stub` or error) or all scores are low, fall back to a compact default trio (`steps`, `clipped-note`, `rain-window`).
- Both Jev (`src/jev.ts`) and `src/local-decider.ts` already implement `traits(words)` over `TRAITS`, so dynamic routing works identically on both providers (and costs ~25 ms / $0 locally).

## 3. Structural draft spec (alongside the writer's verbatim prompt)

Before calling the drafter on a `::: new:` line, classify concrete **structural and engineering invariants**—from both straightforward and poetic prose—and include a short **Structure & craft notes** section in `brief.md` **right beside the writer's original verbatim words**:

- **Closest catalog ancestor:** Already computed by `ask` even when `fits < 0.3` (e.g. a poetic header trap knows its structural ancestor is `hero`/`header`). Tells the drafter what layout ergonomics to respect while inventing a genuinely bespoke look.
- **Content contract:** `empty: true` (self-contained ornament/meter) vs. free prose container vs. `###` structured items (`rubric/sections.html`) vs. photo/media block.
- **Placement / frame slot:** Inline prose flow, wide/full-bleed band, compact aside, or exact `for:` frame slot (replacing `frameOf()`'s brittle keyword split in `src/server/draft.ts`).
- **Craft capabilities:** CSS-only static vs. inline SVG vs. CSS motion (`prefers-reduced-motion`) vs. CSS-only interactive (`<details>` / `:checked`) vs. `look-surface`.
- **Settings hint:** Whether 1–2 natural settings (`size`, `pace`, `tilt`, `count`) fit the request or none are needed.

**Guardrail:** Never let a small classifier prescribe fine-grained visual taste (padding pixels, specific metaphors, color mood) on poetic prompts—frontier drafters interpret poetic craft far better when given concrete structural invariants plus the writer's verbatim prose.

## 4. Verification

- Benchmark `"static 4 examples"` vs. `"dynamic routed examples + structural spec"` using `scripts/bench.ts` across both fast-mode and high-effort drafters (measuring first-pass lint pass rate, brief token reduction, and side-by-side visual screenshots).
- Train the local decision model's Round 3 (or a fast follow-up pass) on the expanded `TRAITS` + structural spec questions so local routing is calibrated as tightly as `ask`/`refine`.

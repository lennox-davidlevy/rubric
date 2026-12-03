# Findings

Active measurements and find-out records from current sittings. Earlier records (slices 1–4, Rune move, shell sittings 1–17, and steps 1–4 through sitting 25) are archived in [archive/app-slice-findings.md](archive/app-slice-findings.md).

## Publish, 2026-12-01 (planning)

- **Unused fonts in the output.** A new site with one post builds to 3.6 MB: all 39 font files and Mermaid are copied from the catalog's `static/` whether the theme or the pages use them. Left for the package step (David, 2026-12-01).
- **Opening the folder from disk does not work.** Links point at folders (`./posts/`), which a browser does not resolve to `index.html` on `file://`. The roadmap asks only for a static host.

## Interface pass, 2026-12-03

- **Killing Hugo mid-publish is not clean.** Stopping Hugo 30–120 ms into a publish leaves partial files and strips `.rubric-built`, so the next publish refuses the folder (`Outcome::Refused`). Publish therefore has no Cancel button.
- **Post-only frame parts off posts.** Forced onto an About page, `post-meta` renders `"January 1, 0001 · 1 min read"` and `pager` links an unrelated page (`cover`, `tags`, `comments` are safe; `author`, `share`, `related` are odd but harmless). All 8 stay constrained to `Posts`.

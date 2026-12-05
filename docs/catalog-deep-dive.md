# Catalog deep dive: themes, skins, parts

Written 2026-12-05 from a research session on `main` (catalog version 14); decisions and a pass over 24 more themes added the same day. Nothing in `catalogs/` was changed. This is the plan for a craft pass on `catalogs/universal/`, to start after spellcheck and linking land. Worked per [workflow.md](workflow.md) on one branch, `catalog`.

## Decided by David, 2026-12-05

1. **One theme per design.** The 47 palette-only variants leave the theme list and stay in `Colors`. Their names keep working as aliases: `::: theme hyde-red` reads as Hyde with the `hyde-red` palette. The 52 variant themes were five skins' colors (Risotto 20, Relearn 12, Hyde 9, Congo 7, Cactus 4); 25 designs remain, and every theme key is a letter or digit.
2. **Four new designs of Rubric's own:** a newspaper or magazine serif, a margin-note book, a portfolio with large pictures, a product landing page.
3. **45 writing parts and 21 site parts** after the first batch (today 40 and 19; the first brief said 18, `catalog.yaml` has 19). Then measure before any second batch.
4. **First batch:** `verse`, `dialogue`, `profile`, `review`, `compare` in the writing; `series`, `to-top` in the frame.
5. **`section` defaults to `tone=tint`.** It changes what `::: section` gives on existing sites.
6. **One retrain of the local model, after the catalog work,** covering three things at once:
   - Round 5's key list. `OPTION_KEYS` has 62 letters and digits and 23 punctuation marks, among them the prompt's own delimiters `*`, `=` and `|`. With 29 themes no Choice needs punctuation.
   - The site-part count. A 21st site part drops every site description from 128 characters to 72 in the local prompt (`buildPartPrefix`: `placeParts.length <= 20 ? 128 : 72`). Seven are longer than 72 today.
   - The new parts and reworded descriptions (the LoRA was trained on v14).
7. **The paid Jev probe is asked for first,** in sitting 6, with its line count.
8. **`theme-switch` is hidden on a dark theme with no light twin.** A dark palette pairs with a light one only where a real twin exists. Twins on disk: Base16, Catppuccin (Latte with Mocha), Gruvbox, PaperColor, Solarized, Tokyo Night, Windows 95, Cactus (dark with light), Relearn (dark with its light), Zen, Tome. None: Apprentice, Dracula, Material, Tender, Terminal, m10c, Relearn Neon, and Catppuccin Frappe and Macchiato unless they share Latte.

## What was done

- Read the catalog, themes, `base.css`, all 24 skins' selectors, `src/theme.ts`, `scripts/look.ts`, `src/core/questions.ts`, `src/local-decider.ts` and `docs/local-decision-findings.md`.
- `bun scripts/theme.ts check`: fit to ship, three warnings (no italic face for Bree Serif, Fira Code, Roboto Flex).
- Drew all 72 themes headless (catalog and stress pages at 360, 768 and 1280 px, stress page in dark too): **0 problems** from `look`'s drawn checks. The pictures in `catalogs/universal/shots/` are from this run; open `shots/index.html`.
- Cropped 49 parts in 25 themes (every skin, plus Paper) at 1280 px, 360 px and dark, and looked at contact sheets of hero, quote, testimonial, callout, cards, table, code, tabs, steps, header, footer, section, pricing, timeline, gallery and people.
- Compared computed styles of elements inside parts against Paper in the other 24 themes, to find where a skin's rule reaches into a part.
- Measured every palette on 24 pairs the checker does not measure, and every pair of palettes for likeness.
- Counted shortcode and partial names across the 637 themes in `reference/hugo-themes/`.

Not done: no paid call. Of the reference themes, only the 24 in "The 24 fetched themes" have their CSS on disk.

## Findings: themes, palettes, type, skins

### Contrast (P)

- **P1. No drawn contrast failure.** Every text and ground pair that `check` measures passes 4.5, and the browser pass found nothing on 648 pages.
- **P2. The two PaperColor palettes are mapped wrong.** `tint` is a saturated color: salmon in `papercolor-light`, magenta in `papercolor-dark`. Every callout, code block and default call-to-action is a slab of it. Their `muted` is as dark as the ink (16.6 and 11.0 on paper), so captions and dates do not recede, and `rule` is 4.1 and 6.2 against the page where every other palette is 1.2 to 2.8. Notice colors on `tint` fall to 1.4 to 3.4.
- **P3. Near-duplicates** (distance over paper, ink, accent, link, muted, band, tint): `blowfish` and `congo-ocean` are the same palette; `hello-friend` and `papermod`; `github` and `hextra`; `hyde` and `relearn-blue`; `hyde-blue` and `hyde-teal`; the Catppuccin dark three.
- **P4. Pairs nobody measures.** They pass today only because no sample nests them:
  - a notice color on `tint` (a tip inside a tinted section, pricing check marks in one): under 4.5 in 20 palettes.
  - `muted` on the four notice tints: 3.7 to 4.5 in 27 palettes (the Catppuccin dark three, m10c, Tokyo Night dark, Zen dark, all ten Hyde, Book, Etch, LoveIt and others).
  - `dark-muted` on `dark-accent-tint`: 3.6 to 4.5 in 10.
  - `dark-warning` and `dark-danger` on `dark-paper` are not in `TEXT_PAIRS` (they pass).
- **P5. Hairlines.** `rule` on `paper` is under 1.3 in 28 palettes (1.16 in Anatole and PaperMod); the checker's floor is 1.15. `dark-rule` on `dark-tint` is 1.01 in LoveIt. An input's border (ink at 30%) is 1.5 to 2.5 everywhere, under the 3.0 a control's edge wants.
- **P6. Dracula's `muted` is its link cyan**, so bylines, captions and descriptions read as links.
- **P7. Dark is drawn on the stress page only.** The catalog page, which holds every part and setting, is never checked in dark.
- **P8. A dark theme has no light side.** For the 20 dark palettes the `dark` group is a second dark, so `theme-switch` changes almost nothing (paper to dark-paper 1.1 to 1.3 in all but one).

### Skins (S)

All 24 skins style bare elements; none scopes them to the prose. `blockquote` in all 24, `hr` in 22, headings in 11, `pre` in 7, tables in 4. The Schematic pull-quote bug was one case of this. The ones found drawn:

- **S1. `blockquote` rules reach `quote` and `testimonial`.** A gray bar behind a testimonial's words in Anatole, Hello Friend, XMin, LoveIt and Geekdoc. A `>` before large and centered quotes and testimonials in Terminal and Risotto (20 themes). Italics forced on large quotes in seven skins and removed from centered ones in 17.
- **S2. Heading rules reach parts.** GitHub's and Hextra's line under `h2` shows in call-to-action, section, tabs, comments and the footer. Schematic justifies the `h3` of steps and timeline.
- **S3. Table rules reach `chart`'s table.** Full grid and capitals in Terminal; borders in XMin, GitHub and Cactus.
- **S4. `pre` rules reach a drawn `diagram`**: a border in XMin, Archie (3 px), Cactus and Hextra.
- **S5. The footer breaks in skins that center it** (Schematic, PaperMod, Bear, XMin, Coder, Hello Friend, Anatole, Blog Awesome, LoveIt): headings centered over left-aligned links in Schematic; in PaperMod one list sits beside the first heading.
- **S6. Skins are thin on parts.** A skin touches 5 to 15 of 59 parts (Blowfish 23, Schematic 30). Cards, steps, code, tabs and pricing look the same in almost every theme; only the frame and type tell themes apart.
- **S7. The `flat` scale erases four parts.** In the 20 Risotto themes every step is 16 px, so a hero's title, a lead, a large quote and the numbers in stats are the size of the writing.

### Type and scales (Y)

- **Y1. Eleven font families are vendored (1 MB), one of them a serif.** 9 of 21 pairings ship no font at all. There is no second book serif, no display serif but Abril Fatface, no grotesk beyond Inter, Roboto and PT Sans.
- **Y2. Three pairings depend on fonts the reader may lack.** `system-mono` (20 themes) asks for Fira Mono and is not vendored; `optima` (XMin) exists on Apple devices only; `verdana` (Bear) is missing on Linux and Android.
- **Y3. Faked italics**: Bree Serif, Fira Code, Roboto Flex (12 Relearn themes) have no italic face.
- **Y4. Long lines.** 11 of 25 scales set a sans at 45 to 54 rem with 16 to 18 px writing, about 90 to 108 characters a line. They copy their sources; 75 is the usual ceiling.
- **Y5. Small print under 13 px** at the widest screen in 9 scales (12.3 px in Relearn, 12 themes).
- **Y6. Paper is the only theme with old-style figures and a text size over 18 px.**

### Names and sentences (T)

- **T1. Grammar:** "a ochre column", "a olive green column", "documentation with near-black with neon pink".
- **T2. Twenty sentences end the same way** ("in plain monospace with every heading the size of the writing, like a text file; after Risotto"), twelve in Relearn's way, nine in Hyde's. The local model reads the first 68 characters, where the color words are, so ranking works; a writer reading the list sees the same sentence 20 times.
- **T3. Order** is the order they were built in. Paper and Schematic lead, then single skins, then the families in blocks of 9, 20, 7 and 12.
- **T4. Missing looks, by what the corpus is tagged or described as:** portfolio or creative 97, landing or product 85, photo or gallery 50, book or typography 42, retro or brutalist 27, résumé 23, magazine or news 21, digital garden or notes 16, academic 12. Rubric has none of the first three, no magazine, no résumé, and only Schematic near the book.

## Findings: parts

### Existing parts (E)

- **E1. Parts answer the screen, not their column.** 17 part files use `@media`; none uses `@container`. Cards inside columns, a section, tabs or beside a sidebar keep three across in a third of the room.
- **E2. The header has no small-screen form.** Links wrap and the search field takes a row of its own. Fine with two links; the sample has two.
- **E3. Tables scroll on a phone when they need not.** `min-width: 32rem` forces a three-column table to scroll at 360 px, the last column is cut mid-letter and nothing shows there is more.
- **E4. People are one to a row on a phone**, each photo the full width (`minmax(10rem, 1fr)` at 360 px).
- **E5. Every table sorts**, with an arrow on each heading, and no setting turns it off.
- **E6. 26 parts have no sample**, so the catalog page, the Parts screen and every theme picture show starter text: stats "0 what it counts", timeline "When — What happened", cards "First, Second, Third", call-to-action "What to do". The cards description promises an icon, a picture and a link; no sample shows one.
- **E7. `kbd` has no style** beyond the code font, and a `diff` code fence has no added and removed colors.
- **E8. Descriptions lose their examples in the local prompt.** 22 of 40 writing descriptions pass 72 characters and are cut. `fold` loses "such as questions and their answers", `cards` loses "such as features or projects", `steps` loses "lessons learned".
- **E9. Known sibling confusions** (`docs/local-decision-findings.md`): columns and cards, buttons and call-to-action and pdf, callout and sidenote, page-contents and sidebar, section and divider, timeline and steps.

### The corpora

- `reference/hugo-themes/`: 637 themes, sparse clones holding layouts, `theme.toml` and licenses. **No CSS is on disk**, so palettes and type cannot be read from it; names and tags can. `report.md` there has the earlier counts.
- `reference/hugo-themes-redux/`: 370 submodules, 24 of them fetched whole on 2026-12-05 (below), the rest empty. 78 have no match in `hugo-themes/` by address (a few, such as Toha and Hello Friend, are there under another path).

### The 24 fetched themes

Read on disk: shortcodes, partial names, and the colors, fonts and sizes in their own style sheets (vendored frameworks left out). `academic` holds no style sheet and `hugo-eureka` is Tailwind classes, so neither gave a palette.

**Parts.** Nothing here asks for a part the plan lacks. What it adds:

- **Heading links** (`doks` `headline-hash`): a link mark beside each heading in the writing, to copy its address. Not a part; a `base.css` and render-hook job. Added to sitting 3.
- **A line of commands** (`cupper` `cmd`, each line with its prompt) backs `code style=terminal`.
- **A list with ticks** (`cupper` `ticks`), **pages under this one** (`hugo-theme-learn` `children`), **files attached to a page** (`learn` `attachments`): second-batch candidates. `children` is the only one no part can do today; `posts` lists posts, not a section's pages.
- **Résumé sections** (`resume-a4`: about, experience, education, languages, publications, word list) confirm the résumé is `timeline`, `progress` and lists with a print layout, which is a theme's work, not a part's.
- **Series, edit this page, experiences** (`hugo-eureka`), **profile intro beside the posts** (`hugo-future-imperfect-slim` `site-intro`, `anubis` `h-card`, `introduction` `about`) back `series`, the `post-meta` value and `profile`.
- Inline pieces again: `kbd` (`hyde-hyde`), `badge` (`papercss`), `icon` (`hugo-scroll`).

**Colors and type, for sittings 2 and 5.** References to look at, not to copy; the last column says what may be taken.

| theme | license | what it is | use |
|---|---|---|---|
| hugo-theme-massively | its own (HTML5 UP terms) | Merriweather writing under Source Sans headings, slate `#212931`, cyan `#18bfef`, a full-screen picture behind the title | magazine and landing: serif writing with sans headings |
| twenty-twenty-hugo | GPL-2.0 | cream `#f5efe0`, crimson `#cd2653`, rule `#dcd7ca`, gray `#6d6d6d`, Inter at large sizes, 58 rem | magazine: the warm ground with one hard accent. Look only |
| hugo-future-imperfect-slim | CC BY 3.0 | Source Sans writing, Raleway headings in spaced capitals, a profile column beside the posts | magazine: the intro column (Rubric sets no capitals in the app; a theme may) |
| mediumish-gohugo-theme | MIT | Merriweather with one green `#1c9963`, post boxes with pictures | magazine: reading-first cards |
| hugo-theme-introduction | Apache-2.0 | Nunito Sans, a 6 rem name, three accents `#ed6a5a` `#f4f1bb` `#75b8c8`, projects as cards | portfolio and landing: the very large title |
| photo-grid | MIT | Lato, grays only, pictures in a tight grid | portfolio: pictures carry it, color stays out |
| hugo-scroll | MIT | Open Sans with Roboto Slab, a full-screen cover, one long page | landing: bands down one page |
| hugo-fresh | MIT | Open Sans, white with `#4fc1ea`, `#f39200`, `#00efb7`, hero and five sections | landing: section order |
| kube | MIT | Lato, black and white with `#1c86f2` and `#ff3366` | landing: two accents on plain black and white |
| doks | MIT | Jost, cool grays, `#d32e9d` in dark | landing and docs: a geometric sans |
| cupper-hugo-theme | MIT | `#111111` on `#fefefe` and nothing else, Miriam Libre bold headings, 40 rem | margin-note book: two colors, weight for hierarchy |
| hugo-researcher | GPL-3.0 | Inconsolata throughout, one red `#dc3545` | margin-note book: restraint. Look only |
| hugo-theme-anubis | MIT | separate light and dark sheets, 42 em, an h-card | light and dark twins done as two palettes |
| hermit | MIT | slate `#494f5c` and `#3b3e48`, teal `#018574`, Trebuchet | a dark that is not black |
| hugo-theme-fuji | Apache-2.0 | periwinkle `#8aa2d3` and violet `#8f82bc`, light and dark | a soft pair for a twin |
| hyde-hyde | MIT | Hyde in IBM Plex Sans with base16 accents | a face for Hyde in place of PT Sans, if wanted |
| hugo-theme-learn | MIT | Work Sans with Novecento, violet `#9c6fb6` | Relearn's source; nothing new |
| papercss-hugo-theme | MIT | hand-drawn: Neucha and Patrick Hand, ink `#41403e`, uneven corners | a sketch look, later |
| hugo.386 | Apache-2.0 | Fixedsys and DOS blue | covered by Windows 95 |
| resume-a4 | MIT | PT Sans, an A4 sheet, amber `#b56b00`, print rules | a résumé theme, later |
| gohugo-theme-ananke, base16, hugo-theme-learn | MIT | system fonts and grays; base16 eighties | nothing new |

Fonts these point to for new pairings, each to be vendored with its license checked first: Merriweather, Source Sans 3, Work Sans, IBM Plex Sans, Jost, Lato, Nunito Sans. A second book serif and a display serif still have to be chosen; none of the 24 has one worth taking.

### What themes build that the catalog lacks (themes of 637 with a shortcode or partial of that name)

| component | themes | in Rubric |
|---|---:|---|
| about or profile block | 82 | `author`, on posts only |
| icon (inline) | 80 | left out on purpose |
| badge or label (inline) | 57 | left out on purpose |
| projects or portfolio | 37 | `cards` |
| series | 35 | none |
| archive by year | 34 | `posts`, no grouping |
| tag cloud | 32 | `tags`, a post's own only |
| donate or support | 27 | `buttons` |
| lightbox or zoom | 25 | `gallery` only |
| GitHub repository card | 23 | `embed` draws a link card |
| experience, skills, education | 22, 22, 18 | `timeline`, `progress` |
| last changed, edit this page | 17 | none |
| terminal or asciinema | 17 | `code`, `embed` |
| back to top | 16 | none |
| FAQ | 15 | `fold` |
| keys (inline) | 15 | left out on purpose |
| friends or blogroll | 14 | `cards` |
| publications | 11 | none |
| typing text | 10 | left out on purpose |
| spoiler | 9 | `fold` |
| link card | 7 | `embed` |
| pull quote, epigraph | 6 | `quote size=large` |
| changelog or release | 4 | `timeline` |
| recipe | 4 | none |
| before and after | 2 | none |
| diff | 2 | code fence |
| now | 2 | none |
| verse or poem | 1 | none |
| pros and cons, comparison matrix | 0 | `columns`, `table` |

The corpus is developers' blogs. It undercounts what writers want (verse, dialogue, reviews, recipes) and overcounts embeds for services.

### New parts: part, or setting

| asked for | answer | why |
|---|---|---|
| verse | **part** | Markdown drops line breaks and indents; a quote is someone else's words |
| dialogue, interview | **part** | several voices with names; `quote` is one voice |
| profile | **part** | the commonest home page there is; `author` is frame-only and `people` is a grid |
| review, pros and cons, verdict | **one part, `review`** | a score with the good and the bad; pros and cons alone would be mistaken for `columns` |
| before and after | **part, `compare`** | two pictures and a slider; no part can be set to do it |
| series | **frame part** | 35 themes; `related` is posts like this one, not the same run in order |
| back to top | **frame part, `to-top`** | 16 themes; one line of CSS, no script |
| FAQ | description | `fold` is it; put "questions and answers" in the first 72 characters |
| bookmark, link card | description | `embed` draws one for any address; say so |
| spoiler | no | a `fold` with other words on it |
| changelog | sample | a `timeline` with lists inside |
| résumé, experience | sample | `timeline` and `progress` |
| projects, booklist, blogroll | sample | `cards` with a picture and a link |
| archive by year | setting | `posts style=by-year` |
| comparison matrix | craft | `table` with check and cross cells and a first column that stays |
| terminal | setting | `code style=terminal`; a part named terminal would be mistaken for `code` |
| diff | craft | colors for a `diff` fence |
| kbd | craft | style `kbd` in `base.css`; inline parts stay out |
| playlist, podcast | craft | `audio` with several files draws a list |
| last changed | setting | a `post-meta shows` value |
| footnotes, bibliography | no | Markdown footnotes and `sidenote` |
| now | no | a page, not a part |
| recipe, facts box, shelf | second batch | after the first is measured; `facts` sits near `glossary`, `stats` and `table` |

Descriptions for the first batch, written to survive the 72-character cut (the builder checks each against `trimDesc`):

- `verse`: A poem or song lyrics, with each line break and indent kept as written.
- `dialogue`: A conversation or interview, each line with the name of who is speaking. Setting `style`: `script` (names beside the lines), `bubbles` (chat bubbles on two sides).
- `profile`: The writer's photo and name with a few lines introducing them. Setting `photo` (image).
- `review`: A verdict on something reviewed: a score, what is good and what is bad.
- `compare`: Two pictures of the same thing, before and after, with a slider between.
- `series` (site): The other posts in the same series as this one, in order.
- `to-top` (site): A button that takes the reader back to the top of the page.

Pairs to probe: `profile` against `hero`, `people` and `testimonial`; `dialogue` against `quote`; `review` against `stats`, `testimonial` and `pricing`; `compare` against `gallery` and `columns`; `series` against `related` and `pager`; `verse` against `quote`.

## The sittings

One branch, `catalog`, one commit a sitting. Sittings 1 and 2 change no part's contract; 3 and 4 bump the catalog version once each.

### 1. Skin leaks, the footer and the checks

Fixes S1 to S5, P4, P7, T1. No part's contract changes and the catalog version stays 14. Written to be handed to a builder as it stands.

**Read first:** `catalogs/universal/assets/css/base.css`, `assets/css/parts/{quote,testimonial,footer,divider}.css`, the skin being changed, `src/theme.ts` (`lint`, `TEXT_PAIRS`), `scripts/look.ts`, `test/theme.test.ts`, `test/skins.test.ts`.

#### 1a. Mark where prose is

A skin's rule for a Markdown quote, rule, heading, table or code block must reach prose and nothing else. Prose is in two places: the page (`.flow`), and the inside of a part that holds the writer's free writing. `.stack` cannot mark the second, because a part's own pieces use it too (`blockquote.stack` in quote and testimonial, `li.stack` in cards).

- Add the class `prose` beside `stack` on the inner wrapper of the parts whose inside is free writing: `layouts/_partials/parts/section.html`, `columns.html` (each column), `fold.html` (both forms), `tabs.html` (the panel's `div.stack`), `callout.html` (its `div.stack`), `sidenote.html`. Not on quote, testimonial, cards, steps, timeline, pricing, call-to-action, hero, stats: their headings and quotes are the part's own pieces.
- `prose` carries no style of its own. Add one comment line for it in `base.css` beside `.stack`.

#### 1b. Scope every skin

In `assets/css/skins/*.css`, every selector whose subject is a block element and which names no class becomes a child of the prose, written with `:where()` so its weight stays what it is today and the order of the sheets still decides:

| today | becomes |
|---|---|
| `blockquote` | `:where(.flow, .prose) > blockquote` |
| `blockquote::before` | `:where(.flow, .prose) > blockquote::before` |
| `hr` | `:where(.flow, .prose) > hr:not(.part)` (a divider is `hr.part.part-divider`) |
| `h2`, `h3`, `h4` | `:where(.flow, .prose) > h2` and so on |
| `h1` | `.page-header h1, :where(.flow, .prose) > h1` |
| `pre` | `:where(.flow, .prose) > pre, :where(.flow, .prose) > .highlight > pre` |
| `table`, `thead`, `tr…`, `th`, `td` | `:where(.flow, .prose) > .table > table`, then `th`, `td` and rows under it (`render-table.html` wraps every Markdown table in `.table`) |

Where a quote, code block or table sits inside a list item in prose it loses the skin's look and keeps `base.css`'s. That is accepted; do not add descendant selectors to catch it.

The selectors to change, by file and line (found by script on `main` at `bc25edc`; lines move, the names do not):

| skin | selectors |
|---|---|
| anatole | `blockquote` 24, `hr` 25 |
| archie | `h2`, `h3` 12, `blockquote` 20, `hr` 21, `pre` 23 |
| bear | `blockquote` 15, `hr` 16 |
| blog-awesome | `blockquote` 13, `hr` 14 |
| blowfish | `blockquote` 30, `hr` 33 |
| book | `h1` to `h4` 23, `blockquote` 24, `hr` 25 |
| cactus | `h2`, `h3` 14, `blockquote` 20, `hr` 21, `pre` 22, `th`, `td` 25 |
| coder | `h2` to `h4` 14, `blockquote` 15, `hr` 16 |
| congo | `blockquote` 15, `hr` 16 |
| etch | `blockquote` 15, `hr` 16 |
| geekdoc | `h1` to `h4` 24, `blockquote` 26, `hr` 27 |
| github | `h2` 14, `blockquote` 17, `hr` 18, `pre` 19, `th`, `td` 20, `tr:nth-child(even)` 21 |
| hello-friend | `blockquote` 15, `pre` 16 |
| hextra | `h2` 13, `blockquote` 15, `hr` 16, `pre` 18 |
| hyde | `h2` to `h4` 38, `blockquote` 40, `hr` 41 |
| loveit | `h2` 15, `h3` 16, `blockquote` 19, `hr` 20 |
| m10c | `blockquote` 34, `hr` 35 |
| papermod | `blockquote` 26, `hr` 27 |
| relearn | `h2` 43, `h3` 44, `blockquote` 45, `hr` 46 |
| risotto | `blockquote` 29, `blockquote::before` 30, `hr` 31 |
| schematic | `h3` 10, 99 to 101, 158, 159, `ul > li::marker` 102, `pre` 118, `blockquote` 209 (keep its `.part-quote.size-normal.align-left blockquote` beside it) |
| terminal | `blockquote` 17, `blockquote::before` 18, `hr` 19, `table`, `th`, `td` 23 to 25 |
| xmin | `pre` 17, `blockquote` 19, `hr` 20, `table`, `thead`, `tr:nth-child(even)`, `th`, `td` 23 to 26 |
| yinyang | `blockquote` 14, `hr` 15 |

Rules already written as `.flow > ul` (Risotto, Terminal) or `.flow > .highlight > pre` (XMin) take the same `:where(.flow, .prose) >` form so nested prose matches the page. Inline rules stay as they are (`:not(pre) > code`, `strong`, `.flow a:not([class])`): code and links inside a part should look like the theme's.

Where a skin means its look for a part too, it says so by the part's name, on its own line: Schematic's quote rule is the model. Three to decide by looking, not by default: whether a heading inside `section`, `columns` and `fold` keeps GitHub's and Hextra's underline (it does, it is prose); whether a divider with `style=line` takes the skin's `hr` look (name `.part-divider.style-line` if so); whether Terminal's table grid belongs on the `table` part (name `.part-table` if so, never `.part-chart`).

#### 1c. The lint

In `lint` (`src/theme.ts`), for files under `assets/css/skins/` only: split each rule's selector list at commas; a selector is an error when it holds no `.`, `#` or `[` and its last compound is one of `h1` to `h6`, `p`, `ul`, `ol`, `li`, `blockquote`, `table`, `thead`, `tbody`, `tr`, `th`, `td`, `pre`, `img`, `hr`, `figure`, `figcaption`, with or without a pseudo-class or pseudo-element. Message: `a bare <element>; scope it to the prose or name the part`. `lint` takes file contents keyed by path, so the check reads the path.

Tests in `test/theme.test.ts`, direct calls to `lint`, one each: `blockquote { }` in a skin path is an error; `:where(.flow, .prose) > blockquote { }` is not; `.part-quote blockquote { }` is not; `:not(pre) > code { }` is not; `blockquote { }` in `assets/css/base.css` is not.

#### 1d. The footer

The sample footer (`samples.yaml`, `footer`) is headings over lists in `.part-footer-links`. Nine skins set `text-align: center` on `.part-footer` (Schematic, PaperMod, Bear, XMin, Coder, Hello Friend, Anatole, Blog Awesome, LoveIt); the lists are flex rows that ignore it.

- `assets/css/parts/footer.css`: `.part-footer { --footer-justify: flex-start; }` and `justify-content: var(--footer-justify)` on `.part-footer-links ul`, `.part-footer-columns` content and `.part-social` inside a footer.
- Each of the nine sets `--footer-justify: center` where it sets `text-align: center`, and drops its own `justify-content` lines for the footer (LoveIt 36, PaperMod 65).
- PaperMod makes `.part-footer-inner` a wrapping flex row (line 62), so a second list sits beside the first heading. Give `.part-footer-links` and `.part-footer-columns` the full row there.
- Look at `footer` and `footer layout=columns` in all nine at 360 and 1280 px.

#### 1e. The checks

- `src/theme.ts`, `TEXT_PAIRS`: add `positive`, `warning`, `danger` on `tint` and on `raised`; `muted` on `accent-tint`, `positive-tint`, `warning-tint`, `danger-tint`; `dark-muted` on `dark-accent-tint`; `dark-warning` and `dark-danger` on `dark-paper`; `accent` and `link` on `raised`. 48 palettes then fail (measured with a scratch script), most by under 0.8; Catppuccin Latte is the furthest of the fixable ones at 3.6. Fix each in `themes/palettes/<name>.yaml` by moving `muted` or the notice color the least that passes, with the palette files' own comment form (`# nudged from #…, to read`). The two PaperColor palettes cannot be nudged; leave them failing these pairs as warnings named in the report, for sitting 2 to remap. Do not weaken a pair to pass.
- `scripts/look.ts`, the browser. `chromium.launch()` fails on this machine: `playwright-core` 1.64.1 wants headless shell build 1248 and `~/.cache/ms-playwright/` holds 1254. One helper used by both `look` and `previews`: `RUBRIC_CHROMIUM` if set; else Playwright's own path if the file exists; else the newest `chromium_headless_shell-*` under `~/.cache/ms-playwright/`; else `chromium` or `chromium-browser` on `PATH`; else a `ThemeError` that names all four. Do not bump `playwright-core` in the same sitting unless the helper cannot be made to work; if bumped, say so in the report.
- `scripts/look.ts`, the temporary folder: `mkdtempSync` happens before `chromium.launch()` and outside the `try`, so a failed launch leaves `rubric-look-*` in the temp folder. Move the launch inside the `try` in both functions.
- `scripts/look.ts`, dark: add `["catalog-dark", "/<theme>/", true]` to the pages drawn.
- `scripts/look.ts`, nested prose, in `inspect`: for each of `blockquote`, `hr`, `h2`, `h3`, `pre`, `table`, take the first that is a child of `main.flow` and the first that is a child of a `.prose`, and report a new kind `nested` when their `border-left-width`, `border-bottom-width`, `border-top-width`, `background-color`, `font-style`, `text-transform`, or `::before` content differ. (Ground color differs by design inside a tinted section; compare a section with `tone=theme`.)
- `page/stress.md`: add a `section tone=theme`, a `columns` and a `fold open=first`, each holding a Markdown quote, a rule, an `##` and a `###` heading, a table and a code fence, so the check above has something to read.
- `themes.yaml`: "a ochre" and "a olive green" take "an"; Relearn Neon's "with near-black with" loses a "with". (Check whether `test/themes.test.ts` or a fixture pins these sentences before changing them.)

#### Done when

1. `bun scripts/theme.ts check`: no errors; the only palette warnings are PaperColor's.
2. `bun scripts/theme.ts look` runs with no wrapper and reports 0 problems on all 72 themes, with `catalog-dark` and `nested` in the run.
3. These are gone, checked in `catalogs/universal/shots/` (each was measured on `main`):
   - testimonial: no ground behind the words in Anatole, Hello Friend, XMin, LoveIt, Geekdoc; no `>` in Terminal and Dracula; upright in Blowfish, Bear, Coder, Blog Awesome, Cactus, Congo, Hextra.
   - quote `size=large` and `align=center`: no `>` in Terminal and Dracula; large is upright in the same seven; centered is italic wherever `quote: italic` is the pairing's.
   - call-to-action, tabs titles, comments, footer headings: no line under the heading in GitHub and Hextra.
   - steps and timeline: headings not justified in Schematic.
   - chart: no grid, borders or capitals on its table in Terminal, XMin, GitHub, Cactus.
   - diagram, drawn: no border in XMin, Archie, Cactus, Hextra.
   - footer: headings and links on one axis in the nine.
4. These are kept: a plain Markdown quote, rule, heading, table and code block look the same as on `main` in every skin, on the page and inside `section`, `columns` and `fold`. Compare `stress-1280.png` before and after for Terminal, GitHub, XMin, Schematic, Risotto (Dracula), Hyde.
5. `bun test`, `bun run typecheck`. `cargo test` is not needed; nothing in `app/` changes.
6. No file changed outside `catalogs/universal/{assets/css,layouts/_partials/parts,page,themes,themes.yaml}`, `src/theme.ts`, `scripts/look.ts`, `test/theme.test.ts`. `previews/` is not remade in this sitting.

### 2. Palettes, type and scales

Fixes P2, P3, P5, P6, P8, Y2 to Y5, S7. The palette and type references are in "The 24 fetched themes".

- Remap `papercolor-light` and `papercolor-dark` from their base16 numbers so `tint`, `muted` and `rule` are a shade, a gray and a hairline.
- Dracula: a `muted` that is not the link.
- Near-duplicates: with one theme per design they are only colors now; drop `congo-ocean` (it is `blowfish`) and pull the others apart.
- Vendor Fira Mono for `system-mono`, its license checked first; give XMin and Bear a vendored face or a fallback list that holds on Linux and Android.
- Italics: add the italic file where one exists, or set `quote: normal` and accept upright emphasis in those three.
- Scales: raise `step--1` to 13 px or more; decide per scale whether a 50 rem measure stays (it is the source's) or comes in to about 44.
- `flat`: hero, lead, large quote and stats get their emphasis from weight, space and rules in the Risotto skin, since size is not available.
- Dark palettes, per decision 8: a palette names its twin (`twin: gruvbox-light`), and `theme-switch` swaps to it; with no twin the switch is not drawn. `anubis` and `fuji` in the fetched themes are the model for a pair kept as two palettes.
- Raise the `rule` floor in `APART` to 1.25 and fix what fails.
- Done when: `check` and `look` pass; previews remade (`theme.ts previews`); the 72 looked at once more in `shots/index.html`.

### 3. Existing parts

Fixes E1 to E8 and the "setting", "sample", "description" and "craft" rows above. Catalog version 15.

- Container queries for cards, columns, pricing, stats, people, gallery, logos: `container-type: inline-size` on each of those parts' own grid wrapper and nowhere else. Never on `.part`: size containment breaks `position: sticky` in the header, sidebar and page contents, and collapses parts that size to their content (buttons, download, a figure's caption). Each query replaces a `@media` in the same file; check each nested in `columns`, `section`, `tabs` and beside a sidebar.
- Header: links fold into a menu under a width, in both layouts, in every skin with a header of its own.
- Table: no forced width; an edge shade when it does scroll; check and cross cells; `sort` setting if David wants it off somewhere.
- People two across on a phone. Figure opens larger on a press, with the gallery's lightbox; confirm it opens, closes and gives focus back inside the app's page pane (a web view the size of the pane, where a full-screen layer and the editor's click-to-follow both act) and in the built site.
- Heading links: a mark beside each `h2` to `h4` in the writing that links to it, from a heading render hook and `base.css`.
- Samples for the 26 parts without one, written as real content, including cards with a picture, an icon and a link, a timeline as a changelog and as a work history, a fold as questions and answers.
- New values: `posts style=by-year`, `code style=terminal`, `post-meta shows` with the date changed. `section` default per decision 5.
- Descriptions: `fold`, `embed`, `cards`, `steps` reworded so the first 72 characters carry the meaning; the six confused pairs in E9 pulled apart in words.
- `kbd`, `diff`, several files in `audio`.
- `samples.yaml`, `examples/` where a part's markup changes, `UPDATE=1 bun test test/fixtures.test.ts`, then read the fixture diff.
- Done when: `check`, `look`, `bun test`, `bun run test:slow` (LSP answers change with descriptions).

### 4. New parts

Catalog version 16. Per decision 4.

- Each part: `catalog.yaml`, `_partials/parts/`, `_shortcodes/`, `assets/css/parts/`, a sample, the stress page, and a look in all 25 designs light and dark at three widths.
- `compare` brings a script, vendored in the catalog. `dialogue` and `verse` are CSS only.
- Skins that draw quotes or cards their own way draw `dialogue`, `review` and `profile` to match.
- Site parts: with `series` and `to-top` there are 21. Either raise the 20 in `buildPartPrefix` or shorten the seven long site descriptions; decided with decision 6.
- Probe lines for each new part and each pair listed above, added to a new `probe/universal-v16.yaml`; run against the stub in tests, against Jev in sitting 6.
- Done when: `check`, `look`, `bun test`, `test:slow`.

### 5. Themes

Per decisions 1, 2 and 8. A proposal first: it moves `themes.yaml`, the theme request, the picker's list, the previews and `test/themes.test.ts`, `test/site-themes.test.ts`.

- Palette variants leave `themes.yaml`. Each old name becomes an alias for a theme and a palette, kept in one place (`themes.yaml`, an `aliases:` group) and honored in all three readers, or an old site breaks in one of them:
  - `src/core/theme-line.ts`: `::: theme hyde-red` resolves to `hyde` with `palette=hyde-red`, and an explicit `palette=` on the line still wins.
  - `layouts/_partials/rubric/theme.html`: a built site whose `params.rubric.theme` is an old name draws the same page as before.
  - the `rubric/themes` answer and the picker: aliases are not rows; a site on an alias marks its theme as current and its palette as current in `Colors`.
  - Test: every one of the 47 names resolves, and builds to the same CSS files as on `main`.
- Sentences rewritten so no two end alike; an order that leads with Rubric's own, then by kind of site.
- The four new designs: each a palette (with a twin where it has a dark), a pairing, a scale and a skin that draws at least hero, quote, callout, cards, header and footer its own way (S6). Fonts vendored with their licenses. References are in "The 24 fetched themes"; the GPL ones are looked at only, and no code is copied from any.
- Done when: `check`, `look`, previews, `bun test`, `cargo test` in `app/`.

### 6. Measure, and the local model

- Ask David, then one `scripts/probe.ts` run: `universal.yaml`, `universal-holdout.yaml` and `universal-v16.yaml` against Jev. Gate: no wrong placement, holdout no lower than before.
- The local model is on `main` already (`src/local-decider.ts`, `ml/`). After `catalog` merges, retrain from `main`: catalog v16, the 29 themes and their aliases, Round 5's key list cut to letters and digits, and the site-part count of 21. One data regeneration and LoRA v5, then its locked suites.
- Update `CLAUDE.md`'s counts and archive this file.

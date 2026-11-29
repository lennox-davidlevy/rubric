# The app's theme picker

After the shell (`docs/app-shell.md`), the first step toward a whole app: a writer chooses how the site looks, in the app. Picker only (David, 2026-11-29); the theme builder is a slice of its own, later. This file holds the brief for the designer; the build plan is added here once the round is reviewed.

## What exists

- 72 themes in `catalogs/universal/themes.yaml`, each a name and one sentence, with a picture of a sample post's first screen (`catalogs/universal/previews/<theme>.png`), its colors and its fonts.
- The server lists them (`rubric/themes`), restyles the writer's own pages while one is looked at (`rubric/previewTheme`), and orders the list by words through one Jev question. The choice is one line in the site's `rubric.md` (`::: theme paper`). All of it works from Neovim (`docs/plan.md`, "Themes").
- The app has no screen for it. The drawer's foot holds one icon, the gear.
- A theme is one palette, one pairing of fonts and one scale of sizes and spacing (72 palettes, 21 pairings, 25 scales in `catalogs/universal/themes/`); the theme line can swap a piece (`::: theme paper palette=dracula`), and the server lists each kind as it lists themes.
- Not built on the server: a sample page for a site with nothing written (`docs/plan.md`, "Themes", last point). The app's picker needs it, so the build plan starts there.

## The Neovim picker, which David likes and the app starts from

`editors/nvim/lua/rubric/themes.lua`, a snacks.nvim picker. A narrow list of names at the left, with `dark` in gray after a dark theme's name; a field above it that filters by name and sentence as it is typed. At the right, for the theme under the cursor: its picture, its name, two rows of color blocks with each color's name under it (paper, ink, accent, muted, rule, tint, band), then `Type`, `Size` and `Pieces` as three short lines, then its one sentence. Moving through the list restyles the writer's pages in the browser; Return writes the choice; Esc puts the theme back. With words on the line the title says what the list was ordered by.

## The brief, as sent (2026-11-29)

**Start from the Neovim picker**, described here, which David uses and likes: a narrow list of names at the left with a filter field above it, and beside it, for the highlighted theme, a picture, its colors as blocks, its type and its one sentence; moving through the list restyles the real page. Carry that into the app: the list of names, the instant filter, and looking by moving. The app has what Neovim lacks, the writer's own page beside the list, restyled as the list is walked, so say what the picture is still for (seeing many at once, or a site with no post) and what of the colors, type and sentence stays, under the fewer-words rule. Where the points below leave a choice open, the Neovim picker's answer is the default.

Design the theme picker for Rubric's app in RubricWindow, replacing the earlier "Theme picker" screen, and list its states in the Overview under a group "Theme". Leave the theme builder as it is; it is not in this round. Keep every token, font, spacing and motion rule. Reuse the panel rows and the Sites screen's pieces where they fit.

What it is for: a writer picks the look of the published site from 72 designed themes. A name means nothing until it is seen, so the writer looks and picks. Each theme has a name, one sentence, a small picture of a sample post, its colors and its fonts. While a theme is looked at, the page pane shows the writer's own post in that theme; leaving without choosing puts the site's theme back.

Rules across the round, David's, and a failed review when broken:

- **Every icon is a Lucide icon** (lucide.dev), named in the Overview beside its control. None is drawn by hand. Check what each reads as alone.
- **An icon where an icon says it, and the fewest words.** No label that repeats what a picture shows. No sentence where a word will do.
- **Keys live in tips**, after the control's name, except in a menu's rows.
- **Never capitals**, and no pills or badges.
- Text states the action or the fact and never addresses the writer. Very few animations, nothing loops.

Design these:

1. **How it is reached.** The Theme icon in the drawer's foot, left of the gear's side (Lucide `palette` unless another reads better). Say what else reaches it, if anything, and its key.
2. **Where it lives.** The writer's own page is the preview, and nothing may be drawn over the page pane. Decide between the picker in the drawer's column, in the writing pane's place, or its own screen with the page beside it, and say why. It must work at the window's narrow width and in page-only view.
3. **72 themes, seen quickly.** Pictures first. Decide grid or list, how many are seen at once, what a tile or row shows beyond the picture (the name; whether the sentence, colors and fonts are shown always, on the highlighted one, or never), and how light and dark themes are told apart without a label.
4. **Finding one.** A field: typing filters at once by name and sentence; words that match no name order the whole list by fit (`warm and bookish`), every theme still there. Say how the two are told apart, or why they need not be.
5. **Looking and choosing.** The highlighted theme restyles the page. Return or a press chooses it, the screen closes and the writing is back. Esc leaves with the site's theme unchanged. The site's current theme is marked.
6. **States.** Open with the current theme marked; one highlighted that is not the current; the field with a filter; ordered by words; nothing matches; pictures still loading; the order could not be asked (the list stays, unordered); a site with no post yet (a sample page stands in); the theme chosen and the screen gone. In Paper, and the main state in Ink too. Linux keys beside the Mac's.
7. **Not the app's theme.** Settings has "App theme" (how the app looks). Say how a writer never confuses the two: the name of this screen, the icon, and where each lives.

8. **The first day, with nothing written.** The theme is most often chosen right after a site is made, before there is a post: the page beside the list would be empty. A sample post stands in (a title, a few paragraphs, a quote, a list, an image), restyled as the list is walked, and is never part of the site. Design this as the main case, not an exception: what the writer sees, and how they can tell it is a sample and not their writing, without a sentence saying so.
9. **Two steps: the theme, then its colors.** A theme sets the whole look (layout, type, spacing, colors). After it, the writer may swap its colors alone for another of the 72 palettes, keeping the rest; Neovim does this with a second list of the same kind. Design the second step: how it is reached from the first (and later, on its own), a palette shown as its colors and not a picture, the page restyled as the list is walked, the theme's own colors marked as where it started and how to get back to them. Either can be changed again at any time, from the same icon: a site a year old opens the picker with its theme and its colors marked, and changing one keeps the other where it can. A writer who wants only step one never has to see step two. Say whether fonts (21) and spacing (25) belong beside colors as the same kind of step, or wait for the builder.

Not in the round: the theme builder; making a theme from words or from a site; Parts; Publish.

At the end: the Menus table's rows for this screen, the words that went, the decisions David might overrule, and what could not be settled.

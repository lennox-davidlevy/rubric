# The app's theme picker

After the shell (`docs/app-shell.md`), the first step toward a whole app: a writer chooses how the site looks, in the app. Picker only (David, 2026-11-29); the theme builder is a slice of its own, later. This file holds the brief for the designer; the build plan is added here once the round is reviewed.

## What exists

- 72 themes in `catalogs/universal/themes.yaml`, each a name and one sentence, with a picture of a sample post's first screen (`catalogs/universal/previews/<theme>.png`), its colors and its fonts.
- The server lists them (`rubric/themes`), restyles the writer's own pages while one is looked at (`rubric/previewTheme`), and orders the list by words through one Jev question. The choice is one line in the site's `rubric.md` (`::: theme paper`). All of it works from Neovim (`docs/plan.md`, "Themes").
- The app has no screen for it. The drawer's foot holds one icon, the gear.

## The brief, as sent (2026-11-29)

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

Not in the round: the theme builder; swapping a theme's palette, fonts or spacing; making a theme from words or from a site; Parts; Publish.

At the end: the Menus table's rows for this screen, the words that went, the decisions David might overrule, and what could not be settled.

# Historic Notes
C61/62 So for this search parts input box, we should hook up jev to this as well, potentially. pattern match first -> if nothing after n ms (to ensure its not just a typo) it shows the suggestions. if its in multiple categories, we have to think of how to render that for the user.

C64 - insert step prefill preview malformed in app. look at `reference/screenshots/instert-steps-malformed.png` to see. It probably should be placed in between the fences `:::`, very similar to how we do it in neovim.

Otherwise things look fantastic!


## D Notes
D9 - right click does not show menu.

## E Notes
E15 i wrote text on the line of the new failed bell but the failed bar is now misplaced. please seee `reference/screenshots/failed-bar-misplaced.png`

## I notes

I13 I changed the date to early summer and it sticks in the front matter, but the app doesnt render and i get the following error in the page:

```sh
the "date" front matter field is not a parsable date: see /home/david/Projects/github/rubric/sites/app-slice/content/posts/coast.md
 logged 1 error(s)
hugo v0.169.0-1da10fc44701c566b1669cdb2d12638f155138bd linux/amd64 BuildDate=2026-10-27T14:52:20Z VendorInfo=gohugoio

Reload Page
```


TBH, the date function is a bit odd, i feel like it should either be a picker so i dont have to knwo the format, or it should be able to accep any type of format and just work. Right now i tried 06/12/2026 and it didnt work either... but i am not sure how to deal with this. early summer should work, but i am guessing we will have other ways of having time sorting. We will need to discuss

Draft is interesting. I think i understand the purpose, ie sorting drafts, finished published posts etc.  There should be some signifier on the rendered page that it is in draft, more than just the quiet line underneath the writing page. lets discuss.


## J notes
Working well, just noticed the hairline vertical line next to i believe an opened post in the drawer. I hate those things, lets get rid of it. There must be a better way to show selected than that kind of decoration. I really dont know design, so ill let you think of it for now.

## K notes
K13 - renamed from harbor log to north harbor, but folder named stayed `harbor log`. 

K16 - after moving the folder, and finding it in the sites, the writing panel opens but nothing is rendered and ctrl-o doesnt show the actual files, nor title of the site. Solved by pressing ctrl-shift-o and seleting the folder north harbor site again, then it renders. So just on that first find folder option into the editor is it missing and not rendering.

K19 - seleted a png as cover, shows as selected, cover not rendered, no image on page.

Random - on a blank page, if i click low down in the page the cursor dissapears, and typing doesnt bring it back. i have to find the line below the title where the cursor changes to an inster text cursor and click and then i am able to type. If the user clicks onto a blank page, the cursor should appear at the place where it can right, not necessarly where the cursor clicked. Like i would expect the cursor to be where the line that is available to write is.

## L notes

L3 - kept clicking until 200, but once the plus disappears, clicking again makes the view panel dissapear, which it shouldnt.

Zooming with keys ie ctrl-+, i am not sure what direction it is zooming in, but i zooms somewhere and is not focused on the cursor, so i lose my spot when i zoom in or out. the zoom should keep the view cenetered, right? either on the cursor or whatever.


L9 - i am not sure what "whole" means, but the view on page is not representative of the page. It doesnt show the whole page, and I wonder if it would make sense for the zoom in out to look more like mural or figma ect, so zooming out isnt reducing or increasing the font size once we get below 100% but rather zooms out on the page itself... does that make sense?

I am skipping L10 because it is def not representative of what should be shown, so seeing paragraphs wont help

I think view / zoom for the page needs to be reworked. 

## L Notes fix

I think we have to still work on view of the page, there are issues with it, the way it looks, the differences between in the app and in the borwser itself, the way zoom out feels etc. I think this will have to be done later, in its own slice. For now i will commit.


## M notes fix

Settings only accessible via ctrl-, is not correct. the drawer having a footer that says "site settings", also not great, especially when it has very little functionality, even in the future. I feel like there must be a better way to do all of this. I had to update the site settings behavior because ever keystroke was written to hugo.toml which restarted hugo config each time, which is not great. 

There are many stylistic choices that will be decided once we have this done, about where things live, how they feel etc. but these are my notes for M

## O/P notes

Tried to set jev key in settings, it says "set outside the app" add key, doesnt work.

O15 can't dcontinue. stop until fixed.

O18 - When switching between harnesses, ie claude and opencode, there should be some kind of loading for the avialble models, opencode has a significant dealy >1s so i click opencode and see opus, sonnet etc, and then it shows the actual opencode stuff. 

I imagine this will be similar with othe r harnesses.

O20 - I see `test` when i hover i see a tool tip appear to the left of the the drafting menu that says `Test` have no idea what that is. the tool drop down is pretty good, with claude coed and opencode, but we have to prepare for more than 2, maybe a slick drop down? When i move to opencode the menu extends to the bottom of the page, which can be solved with a better design. drop down with scroll and set height might be better, maybe with a filter at the top (blazingly fast though), for things like opencode having a ton fo model ooptions.

same issue with effort. its messy, in one row, maybe a drop down? is this something we bring to claude design?

Also, i see what `test` is supposed to mean now. It says the model that that draft will use. We should also have gorgeous harness specific icons (claude, opencode, pi, codex etc) to the left of the model. so it would look like <claude icon> sonnet and maybe a energy meter? elegant simple etc, for low, mdedium high xhigh effort? dynamic of course. energy meter being clear and intuitive and elegant. we will discuss this.

The keep tool tip after draft next to the check, its not aligned with teh check box, it is lsightly higher, so that needs to be fixed.

## R and S notes
R4 I do not see the value of the tool tip for `test` when moved to opencode it just says what i have? Get rid of it. Not necessary.


S4 - jev key in settings is better. Save Key is too tall compared to rest when lit up. Also. Just `Save` always less is more.

General. Always err to white/black border outlines never glowing blue, for all menus, including the drawer where we see the pages. a selected page has that blue border. make rule, no glowing borders, err to white or black hairline.

## U Notes

U7 - i dont love the bold lettering that i see, anywhere tbh I want less bold everywhere, we can do the rest of the app on polish, but for the delete jev key, no bold and also `Parts stop being suggested` get rid of that. just have `confrim remove whatever` or whatever is standard. If you can articulate, and define what about this type of writing in UIs that i hate, over explanation, etc, somehow, get it to my global config so Less is more, less wordy, etc is unified. i dunno, i just hate it.


For the date picker... the calendar is good. lets ensure that the selected date is erred to white or black box with opposite color, its colored right now, like the rest, i think also the tool choices ie claude or opencode have a blue checkmark same with save button. might be ok if its limited to only very important things? ok i digress.

So for the date picker. We can't just have a particular format of date and also allow people to write the date. it will be too confusing.

i tried 06/20/26 which didnt work. you know? So either we have a catch for all potential dates (i am unsure rust has an equivalent date package like node, but there was one that could guess all reasonable dates based on input), or we do something different.

Pressing drraft makes the rendered page jump and and down like its trying to scroll up or down and then stop. removing it same thing. Dunno whats going on there. 

## W notes

Make the draft menu over the caret after tab wider, for opencode openai/got-6-s.... its all cut off. I feel like the hot key is not necessary... but we may have to rework what feels comfortable for a user. The hot key is def not necessary, almost anywhere tbh, other than a tool tip. i want to get rid of all of them, and if i am missing them, we can put them back. Its also not immediately clear that a user can click on the `test` to change the harness/model/effort. Maybe that is where we have some kind of lucide `sliders-horizontal` icon to say hey you can click this if you want to change this.

I just realized you can press `right` and it opens that settings, which is clever, but is it obvious? we will have to discuss this, but i like the behavior if not the key itself, and the fact i didnt know i could do it

W16 - in settings, when i select a claude - sonnet - xhigh and then click opencode and go back, claude is back to opus, but effort stays. same with opencode. I think because this is a setting that can cost money, we should have a confirm in the settings when changed. 

When i change the drafter from the caret via tab <right>, and i select opencode, it isnt transfered to settings, but i am wondering if thats how it should be? shoudl it be just for this draft? and our global settings should be consistent? this is ux stuff i guess. I am not sure. 


## W notes

takes from caret drafter. When there are three, the checkk mark doesnt stay on the selected compon3ent. if it is the last take, i move the selector up one, then two and the check goes to the second one instead of the staying on the 3rd one. Bug

---

## Local decision model (Settings → Decision model → Local)

In the app: Settings → Decision model → `Local`. Neovim or a terminal: start Rubric with `RUBRIC_DECIDER=local`. No `TYPESAFE_API_KEY` needed; optional `RUBRIC_LOCAL_THREADS=4` simulates a laptop CPU. Confirm `.rubric/cache.json` records `rubric-local-qwen3-0.6b-v6` and leaves Jev cache entries separate. The choice is the site process's, so Neovim on the same site follows it.

| Row | Action | Expected |
|---|---|---|
| LD0 | `bun run app`, open Settings, switch Decision model to `Local`, then back to `SaaS` | The open page's `:::` lines are picked again by the chosen one; with `Local`, no Jev key row, key sheet or `No Jev key` |
| LD1 | Decision model `Local` and no Jev key; open a page and type `::: a large pull quote` | Places `quote size=large` locally in ~50–90 ms with no Jev key error |
| LD2 | Type a loose functional directive with no part name: `::: something to grab the attention of the readers` | Places a fitting part (`callout`, `hero`, or `call-to-action`) rather than `nothing-fits` |
| LD3 | Type a poetic noun-trap: `::: a header that gives me the feeling I cooked steak this afternoon and didn't get to eat it` | Resolves to `nothing-fits` (offers `::: new:` and `Similar parts`) — never silently places a plain `hero` or `header` |
| LD4 | Type an interactive OOD directive: `::: a mortgage calculator` | Resolves to `nothing-fits` cleanly |
| LD5 | Refine a pinned part: `::: quote : make it large with a soft shadow` | Applies `size=large shadow=soft` with no `beyond` warning |
| LD6 | Refine a pinned part with a bespoke request: `::: quote : make the corners look hand-torn` | Flags `beyond` (offers custom drafting/variant rather than silently ignoring) |
| LD7 | In `rubric.md`, type `::: theme warm dark programmer monospace with amber links` | Orders the theme picker with `terminal` near the top |
| LD8 | Keep a custom drafted part under `parts/<name>/`, then type a directive matching it | Prefix refreshes automatically on the next ask and recognizes the new custom part |
| LD9 | Run `bun scripts/probe.ts --local probe/universal.yaml --catalog universal` | Completes offline at $0 cost with `model rubric-local-qwen3-0.6b-v6` and saves a run under `probe/runs/` |
| LD10 | Stop Rubric (`rubric stop` or close editor) and run `pgrep -a llama_worker` | Zero lingering `llama_worker` processes remain |




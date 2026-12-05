The hard cases, drawn in each theme: what a writer will one day type, at its worst. `bun scripts/theme.ts look` draws this page at three widths, checks that nothing scrolls sideways and that every piece of writing can be read against what is behind it, and saves a picture of each.

A long address in the middle of a sentence, https://example.com/notes/2026/the-walk-home/a-very-long-address-with-no-spaces-in-it-at-all, and a long word, Donaudampfschifffahrtsgesellschaftskapitän, must both wrap rather than push the page wider than the screen.

Every kind of text in one paragraph: **strong**, *emphasis*, ***both***, `inline code`, a [link](#), <mark>a highlight</mark>, <abbr title="HyperText Markup Language">HTML</abbr>, <kbd>Ctrl</kbd>+<kbd>C</kbd>, H<sub>2</sub>O, x<sup>2</sup>, figures 1234567890 in the writing, and a footnote.[^note]

## A heading long enough to wrap onto a second line on a phone, and maybe on a laptop too

Writing straight after a heading.

### A third-level heading

#### A fourth-level heading

1. An ordered list that runs past nine items,
2. so the two-digit markers have to hang in the margin too.
3. Three
4. Four
5. Five
6. Six
7. Seven
8. Eight
9. Nine
10. Ten, with a nested list:
    - one
    - two, with a sentence long enough to wrap, so the second line lines up under the first and not under the marker.

> A plain Markdown quote, not a part.
>
> With a second paragraph.

```go
// A comment, in the muted color.
func walk(miles int) string {
	return fmt.Sprintf("%d miles, and a line long enough that it has to scroll inside its own box rather than widen the page", miles)
}
```

| Date | Route | Miles | Weather | Notes |
|------|-------|------:|---------|-------|
| Jan 2, 2026 | Reservoir, canal | 2.1 | Rain | The lower path flooded at the gate |
| Feb 14, 2026 | Canal only | 1.4 | Clear | Herons |
| Mar 30, 2026 | Reservoir, canal, the long way past the gasworks | 3.6 | Wind | — |

---

{{< section tone="theme" >}}
> A quote inside a part.

---

## A heading inside a part

### A third-level heading inside a part

| Route | Miles |
|-------|------:|
| Canal | 1.4 |

```go
func inside() {}
```
{{< /section >}}

{{< columns >}}
> A quote in the first column.

## A heading in a column

### A third-level heading in a column

| Route | Miles |
|-------|------:|
| Canal | 1.4 |

```go
func inside() {}
```

---

The second column.
{{< /columns >}}

{{< fold open="first" >}}
## A question, as the fold's summary

> A quote inside a fold.

---

### A third-level heading inside a fold

| Route | Miles |
|-------|------:|
| Canal | 1.4 |

```go
func inside() {}
```
{{< /fold >}}

{{< hero >}}
# A hero with no picture and a title long enough to wrap

The line under it, which also runs on.
{{< /hero >}}

{{< quote size="large" cite="Someone with a long name, in a book with a long title, 1987" >}}
A large quote long enough to run onto three or four lines, so the hanging marks and the balance of the lines can be seen.
{{< /quote >}}

{{< quote align="center" cite="A proverb" >}}
A centered quote at normal size.
{{< /quote >}}

{{< callout kind="note" >}}
A note with a list in it:

- one, with `code`
- two, with a [link](#)
{{< /callout >}}

{{< callout kind="warning" >}}
A warning, with **strong** writing and a [link](#).
{{< /callout >}}

{{< callout kind="tip" >}}
A tip.
{{< /callout >}}

{{< buttons align="center" >}}
[A button with a label long enough to wrap on a phone](#) [Short](#)
{{< /buttons >}}

{{< section tone="dark" width="full" >}}
## Everything inside a dark band

Writing with a [link](#), **strong**, `code` and a footnote-free aside.

{{< quote size="large" cite="Inside the band" >}}
A large quote on the dark ground.
{{< /quote >}}

{{< callout kind="warning" >}}
A warning inside the band, with a [link](#).
{{< /callout >}}

{{< callout kind="note" >}}
A note inside the band.
{{< /callout >}}

{{< divider style="ornament" >}}
{{< /divider >}}

{{< buttons >}}
[Filled](#) [Outlined](#)
{{< /buttons >}}

```js
// Code on the dark ground.
const miles = 2; // and a string: "two"
```
{{< /section >}}

{{< section tone="tint" width="wide" edge="raised" >}}
A wide, tinted, raised box, with a [link](#) and a caption-colored aside in a quote:

{{< quote cite="The tint" >}}
Muted writing on the tint.
{{< /quote >}}
{{< /section >}}

{{< section edge="raised" >}}
A raised box at the width of the writing.
{{< /section >}}

{{< section edge="outlined" >}}
An outlined box.
{{< /section >}}

{{< fold summary="A fold whose summary is long enough to wrap onto a second line on a phone" >}}
What was folded away.
{{< /fold >}}

{{< figure width="full" >}}
![A picture edge to edge](/images/sample.jpg)

A caption under a full-width picture, long enough to wrap onto a second line.
{{< /figure >}}

{{< gallery >}}
![A gallery of one picture](/images/gallery/sample-1.jpg)
{{< /gallery >}}

{{< posts style="cards" >}}
{{< /posts >}}

{{< posts style="dated" >}}
{{< /posts >}}

{{< posts style="by-year" >}}
{{< /posts >}}

A table with too many columns for a phone, which has to scroll:

| Date | Route | Start | End | Miles | Minutes | Weather | Wind | Notes |
|------|-------|-------|-----|------:|--------:|---------|------|-------|
| Jan 2 | Reservoir | The last bus stop | The lock | 2.1 | 48 | Rain | South | The lower path flooded |
| Feb 14 | Canal | The gasworks | The lock | 1.4 | 30 | Clear | None | Herons |

```diff
 func walk(miles int) string {
-	return fmt.Sprint(miles)
+	return fmt.Sprintf("%d miles", miles)
 }
```

{{< code style="terminal" >}}
```
rubric new field-notes
rubric
```
{{< /code >}}

Grids inside parts, which fold to the room they are in:

{{< columns >}}
{{< cards >}}
### One

A card in a column.

### Two

Another.

### Three

And a third.
{{< /cards >}}

---

{{< people >}}
- ![Ruth Okafor](/images/gallery/sample-1.jpg) **Ruth Okafor**, editor
- ![Sam Lee](/images/gallery/sample-2.jpg) **Sam Lee**, designer
- ![Ana Ruiz](/images/gallery/sample-3.jpg) **Ana Ruiz**, writer
{{< /people >}}
{{< /columns >}}

{{< section >}}
{{< stats >}}
- **412** miles walked
- **36** posts
- **1,280** readers
{{< /stats >}}
{{< /section >}}

{{< tabs >}}
## Plans

{{< pricing >}}
### Reader

**Free**

- Every post

[Start reading](#)

### Supporter

**$5 a month**

- Early drafts

[Become a supporter](#)
{{< /pricing >}}

## Logos

{{< logos >}}
![North](/images/logos/north.svg)
![Harbor](/images/logos/harbor.svg)
![Fieldwork](/images/logos/fieldwork.svg)
{{< /logos >}}
{{< /tabs >}}

Each line kept, one long enough to wrap and hang:

{{< verse >}}
The bus stopped running in April,
  so I walk the last two miles,
    past the reservoir, the lock, the gasworks going dark, and a line long enough to wrap on a phone.

A second verse, with *emphasis* and a [link](#).
{{< /verse >}}

{{< dialogue >}}
**Ruth Okafor, editor at Northfield Press:** A name long enough to wrap, and a line long enough to wrap beside it on a laptop too.

**Sam:** A short answer.

They walked on.
{{< /dialogue >}}

{{< dialogue style="bubbles" >}}
**Ruth:** A bubble with a [link](#) and `code`, long enough to wrap onto a second line.

**Sam:** Short.

**Sam:** A second line by the same voice.
{{< /dialogue >}}

{{< profile photo="/images/gallery/sample-2.jpg" >}}
## A name long enough to wrap beside the photo on a phone

A few lines with a [link](#) about who they are.
{{< /profile >}}

{{< review >}}
**4.5 out of 5**

The verdict, with a [link](#).

### Good

- A point long enough to wrap onto a second line in its column

### Bad

- One
{{< /review >}}

{{< compare >}}
![A label long enough to cover a good part of the picture](/images/gallery/sample-1.jpg)
![After](/images/gallery/sample-3.jpg)

A caption under the two pictures.
{{< /compare >}}

{{< section tone="dark" >}}
{{< dialogue style="bubbles" >}}
**Ruth:** Bubbles on the dark ground, with a [link](#).

**Sam:** And an answer.
{{< /dialogue >}}

{{< review >}}
**3 out of 5**

### Good

- On the dark ground

### Bad

- Also on it
{{< /review >}}
{{< /section >}}

[^note]: A footnote, smaller, with a [link](#) back.

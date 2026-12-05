// Builds every fixture's content with Hugo and the slice catalog, so the
// preprocessor can never write a shortcode call that the catalog's shortcodes
// reject. Skipped when hugo is not on the path.

import { expect, test } from "bun:test";
import { siteArgs } from "./testing-site.ts";
import { hugoPath } from "../src/hugo.ts";
import { mkdtempSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fixtureNames, runFixture } from "./fixtures.ts";

const root = join(import.meta.dir, "..");
const hugo = hugoPath();

test.skipIf(!hugo)("every fixture builds in Hugo", () => {
  const site = mkdtempSync(join(tmpdir(), "rubric-hugo-"));
  try {
    writeFileSync(
      join(site, "hugo.toml"),
      readFileSync(join(root, "sites/slice/hugo.toml"), "utf8").replace(
        /^themesDir = .*$/m,
        `themesDir = ${JSON.stringify(join(root, "catalogs"))}`,
      ),
    );
    mkdirSync(join(site, "content/posts"), { recursive: true });
    for (const name of fixtureNames()) {
      writeFileSync(join(site, "content/posts", `${name}.md`), runFixture(name).content);
    }

    const build = Bun.spawnSync([hugo!, "--quiet", ...siteArgs(site), "-d", join(site, "public")]);
    expect(build.stderr.toString()).toBe("");
    expect(build.exitCode).toBe(0);

    const nested = readFileSync(join(site, "public/posts/nested/index.html"), "utf8");
    expect(nested).toContain(`<section class="part-section tone-dark surface-flat shadow-deep">`);
    expect(nested).toContain(`<aside class="part-callout kind-aside">`);
    const words = readFileSync(join(site, "public/posts/words/index.html"), "utf8");
    expect(words).toContain(`<figure class="part-quote size-large align-center">`);
    expect(words).toContain("::: a spreadsheet of my taxes");
  } finally {
    rmSync(site, { recursive: true, force: true });
  }
});

// When the theme changes in hugo.toml, Hugo rebuilds with the new skin a
// moment before Rubric rewrites the page, so for that build the page can
// still hold another skin's parts and settings. That build must not fail:
// a failed build left the old theme's page in the browser.
test.skipIf(!hugo)("a part or setting another skin brings is left out, not an error", () => {
  const site = mkdtempSync(join(tmpdir(), "rubric-hugo-skin-"));
  const build = (body: string) => {
    writeFileSync(join(site, "content/posts/p.md"), `---\ntitle: P\n---\n\n${body}\n`);
    return Bun.spawnSync([hugo!, "--quiet", ...siteArgs(site), "-d", join(site, "public")]);
  };
  try {
    writeFileSync(
      join(site, "hugo.toml"),
      readFileSync(join(root, "testing/hugo.toml"), "utf8")
        .replace(/^themesDir = .*$/m, `themesDir = ${JSON.stringify(join(root, "catalogs"))}`)
        .replace(/^theme = "(?!universal).*"$/m, `theme = "paper"`),
    );
    mkdirSync(join(site, "content/posts"), { recursive: true });

    const ok = build(`{{< callout kind="tip" icon="lightbulb" >}}\nHello.\n{{< /callout >}}\n\n{{< lead >}}\nA larger opening.\n{{< /lead >}}`);
    expect(ok.stderr.toString()).toBe("");
    expect(ok.exitCode).toBe(0);
    const html = readFileSync(join(site, "public/posts/p/index.html"), "utf8");
    expect(html).toContain(`class="part part-callout kind-tip"`);
    // The icon is the catalog's, so every skin draws it; only Blowfish marks it has-icon.
    expect(html).toContain(`class="part-callout-icon"`);
    expect(html).not.toContain("has-icon");
    expect(html).toContain(`class="part part-lead"`);
    expect(html).toContain("<p>A larger opening.</p>");

    const bad = build(`{{< callout nonsense="x" >}}\nHello.\n{{< /callout >}}`);
    expect(bad.exitCode).not.toBe(0);
  } finally {
    rmSync(site, { recursive: true, force: true });
  }
});

// The parts the imported themes brought: each reads its plain block, and says
// so when the block has nothing it can use.
test.skipIf(!hugo)("a map, a PDF, a file tree and progress bars draw from their blocks", () => {
  const site = mkdtempSync(join(tmpdir(), "rubric-hugo-parts-"));
  try {
    writeFileSync(
      join(site, "hugo.toml"),
      readFileSync(join(root, "testing/hugo.toml"), "utf8").replace(/^themesDir = .*$/m, `themesDir = ${JSON.stringify(join(root, "catalogs"))}`),
    );
    mkdirSync(join(site, "content/posts"), { recursive: true });
    writeFileSync(
      join(site, "content/posts/p.md"),
      [
        "---", "title: P", "---", "",
        `{{< map zoom="street" >}}\n51.5055, -0.0754\n\nBy the river.\n{{< /map >}}`,
        "{{< map >}}\nsomewhere nice\n{{< /map >}}",
        "{{< pdf >}}\n/files/route.pdf\n\nThe route.\n{{< /pdf >}}",
        "{{< file-tree >}}\n- pages/\n  - about.md\n- hugo.toml\n{{< /file-tree >}}",
        "{{< progress >}}\n- Miles: 72%\n- Too many: 140%\n{{< /progress >}}",
      ].join("\n\n"),
    );
    const build = Bun.spawnSync([hugo!, "--quiet", ...siteArgs(site), "-d", join(site, "public")]);
    expect(build.stderr.toString()).toBe("");
    const html = readFileSync(join(site, "public/posts/p/index.html"), "utf8");
    expect(html).toContain(`class="part part-map zoom-street"`);
    expect(html).toMatch(/embed\.html\?bbox=-0\.0799.*marker=51\.50550/);
    expect(html).toContain("By the river.");
    expect(html).toContain("This map needs its place as a first line");
    expect(html).toContain(`data="/files/route.pdf"`);
    expect(html).toContain(`<li class="is-folder">pages/`);
    expect(html).not.toContain(`<li class="is-folder">hugo.toml`);
    expect(html).toContain(`aria-valuenow="72"`);
    expect(html).toContain(`<span>Miles</span>`);
    expect(html).toContain(`aria-valuenow="100"`);
  } finally {
    rmSync(site, { recursive: true, force: true });
  }
});

// What the parts draw from their blocks in catalog 15: a link mark on the
// writing's headings but not on a part's titles, a picture that opens
// larger unless the writer linked it, a table that can be kept unsorted, a
// player for each file of a playlist, prompts on a terminal's commands, and
// posts under a heading for each year.
test.skipIf(!hugo)("headings, figures, tables, playlists, terminals and archives draw from their blocks", () => {
  const site = mkdtempSync(join(tmpdir(), "rubric-hugo-v15-"));
  try {
    writeFileSync(
      join(site, "hugo.toml"),
      readFileSync(join(root, "testing/hugo.toml"), "utf8").replace(/^themesDir = .*$/m, `themesDir = ${JSON.stringify(join(root, "catalogs"))}`),
    );
    mkdirSync(join(site, "content/posts"), { recursive: true });
    writeFileSync(join(site, "content/posts/old.md"), "---\ntitle: Old\ndate: 2024-03-01\n---\n\nOld.\n");
    writeFileSync(
      join(site, "content/posts/p.md"),
      ["---", "title: P", "date: 2026-01-02", "---", "",
        "## In the writing",
        "{{< tabs >}}\n## Tab one\n\nOne.\n\n## Tab two\n\nTwo.\n{{< /tabs >}}",
        "{{< figure >}}\n![A walk](/images/walk.jpg)\n\nThe walk.\n{{< /figure >}}",
        "{{< figure >}}\n[![A map](/images/map.jpg)](https://example.com/map)\n{{< /figure >}}",
        `{{< table sort="none" >}}\n| A | B |\n|---|---|\n| ✓ | ✗ |\n{{< /table >}}`,
        "{{< audio >}}\nTwo episodes.\n\n- [First](/audio/one.mp3)\n- [Second](/audio/two.mp3)\n{{< /audio >}}",
        `{{< code style="terminal" >}}\n\`\`\`\nls\n\`\`\`\n{{< /code >}}`,
        `{{< posts style="by-year" >}}\n{{< /posts >}}`,
      ].join("\n\n"),
    );
    const build = Bun.spawnSync([hugo!, "--quiet", ...siteArgs(site), "-d", join(site, "public")]);
    expect(build.stderr.toString()).toBe("");
    const html = readFileSync(join(site, "public/posts/p/index.html"), "utf8");
    expect(html).toMatch(/<h2 id="in-the-writing">In the writing<a class="heading-link" href="#in-the-writing"/);
    const tabs = html.slice(html.indexOf("part-tabs"), html.indexOf("part-figure"));
    expect(tabs).toContain("Tab one");
    expect(tabs).not.toContain("heading-link");
    expect(html).toContain(`<a class="part-figure-zoom" href="/images/walk.jpg">`);
    expect(html).toContain(`href="https://example.com/map"`);
    expect(html.match(/part-figure-zoom/g)?.length).toBe(1);
    expect(html).toMatch(/class="part part-table[^"]*">/);
    expect(html).not.toContain("data-sortable");
    expect(html).toContain(`<td class="is-check"`);
    expect(html).toContain(`<td class="is-cross"`);
    expect(html.match(/<audio src="\/audio\/(one|two)\.mp3"/g)?.length).toBe(2);
    expect(html).toMatch(/<span class="gp">\$/);
    expect(html.match(/class="post-list-year">(\d+)/g)).toEqual(['class="post-list-year">2024']);
  } finally {
    rmSync(site, { recursive: true, force: true });
  }
});

// A part split into titled pieces splits only at its own headings: cards
// inside a step keep theirs, and the step stays one step.
test.skipIf(!hugo)("a part's pieces are split at its own headings, not those of a part inside it", () => {
  const site = mkdtempSync(join(tmpdir(), "rubric-hugo-nest-"));
  try {
    writeFileSync(
      join(site, "hugo.toml"),
      readFileSync(join(root, "testing/hugo.toml"), "utf8").replace(/^themesDir = .*$/m, `themesDir = ${JSON.stringify(join(root, "catalogs"))}`),
    );
    mkdirSync(join(site, "content/posts"), { recursive: true });
    writeFileSync(
      join(site, "content/posts/p.md"),
      ["---", "title: P", "---", "",
        "{{< steps >}}\n### One\n\nFirst.\n\n{{< cards >}}\n### Card A\n\nA.\n\n### Card B\n\nB.\n{{< /cards >}}\n\n### Two\n\nSecond.\n{{< /steps >}}",
      ].join("\n"),
    );
    const build = Bun.spawnSync([hugo!, "--quiet", ...siteArgs(site), "-d", join(site, "public")]);
    expect(build.stderr.toString()).toBe("");
    const html = readFileSync(join(site, "public/posts/p/index.html"), "utf8");
    const steps = html.slice(html.indexOf("part-steps"), html.lastIndexOf("</ol>"));
    // Two steps, the cards whole inside the first.
    expect(steps.match(/<li>/g)?.length).toBe(2);
    const first = steps.slice(0, steps.indexOf("Second."));
    expect(first).toContain("Card A");
    expect(first).toContain("Card B");
    expect(first).toContain("part-cards");
  } finally {
    rmSync(site, { recursive: true, force: true });
  }
});

// A block with no headings of its own makes each part placed straight in it
// an item: two parts in a steps block are two steps, with no empty heading.
// Only the parts it holds directly: a quote inside the cards stays there. A
// fold, which needs a title for each item, keeps its one section.
test.skipIf(!hugo)("parts placed straight in a block with no headings are its items", () => {
  const site = mkdtempSync(join(tmpdir(), "rubric-hugo-items-"));
  try {
    writeFileSync(
      join(site, "hugo.toml"),
      readFileSync(join(root, "testing/hugo.toml"), "utf8").replace(/^themesDir = .*$/m, `themesDir = ${JSON.stringify(join(root, "catalogs"))}`),
    );
    mkdirSync(join(site, "content/posts"), { recursive: true });
    writeFileSync(
      join(site, "content/posts/p.md"),
      ["---", "title: P", "---", "",
        "{{< steps >}}\n{{< cards >}}\n### Card A\n\nA.\n\n{{< quote >}}\nDeep.\n{{< /quote >}}\n{{< /cards >}}\n\n{{< quote >}}\nSaid.\n{{< /quote >}}\n{{< /steps >}}",
        "{{< fold >}}\n{{< quote >}}\nFolded.\n{{< /quote >}}\n{{< /fold >}}",
      ].join("\n\n"),
    );
    const build = Bun.spawnSync([hugo!, "--quiet", ...siteArgs(site), "-d", join(site, "public")]);
    expect(build.stderr.toString()).toBe("");
    const html = readFileSync(join(site, "public/posts/p/index.html"), "utf8");
    const start = html.indexOf(`class="part part-steps"`);
    const steps = html.slice(start, html.indexOf("</ol>", html.indexOf("Said.")));
    const items = steps.split("<li>").slice(1);
    expect(items.length).toBe(2);
    expect(items[0]).toContain("part-cards");
    expect(items[0]).toContain("Deep.");
    expect(items[1]).toContain("Said.");
    expect(steps).not.toMatch(/<h3[^>]*>\s*<\/h3>/);
    const fold = html.slice(html.indexOf("part-fold"));
    expect(fold).toContain("Folded.");
    expect(fold.slice(0, fold.indexOf("Folded."))).not.toContain("part-fold-group");
  } finally {
    rmSync(site, { recursive: true, force: true });
  }
});

// The marks around a part are only for a part that draws something: a frame
// part with nothing to show leaves its side column out, as before.
test.skipIf(!hugo)("a frame part that draws nothing leaves no side column", () => {
  const site = mkdtempSync(join(tmpdir(), "rubric-hugo-empty-"));
  try {
    writeFileSync(
      join(site, "hugo.toml"),
      readFileSync(join(root, "testing/hugo.toml"), "utf8").replace(/^themesDir = .*$/m, `themesDir = ${JSON.stringify(join(root, "catalogs"))}`),
    );
    mkdirSync(join(site, "content/posts"), { recursive: true });
    mkdirSync(join(site, "content/rubric-frame"), { recursive: true });
    writeFileSync(join(site, "content/rubric-frame/index.md"), JSON.stringify({ title: "f", build: { render: "never", list: "never" }, frame: [{ part: "page-contents", settings: {} }], theme: { name: "paper" } }));
    writeFileSync(join(site, "content/posts/plain.md"), "---\ntitle: Plain\n---\n\nOne paragraph.\n");
    writeFileSync(join(site, "content/posts/headed.md"), "---\ntitle: Headed\n---\n\n## One\n\nA.\n\n## Two\n\nB.\n");
    const build = Bun.spawnSync([hugo!, "--quiet", ...siteArgs(site), "-d", join(site, "public")]);
    expect(build.stderr.toString()).toBe("");
    const shell = (p: string) => readFileSync(join(site, `public/posts/${p}/index.html`), "utf8").match(/class="shell[^"]*"/)?.[0];
    expect(shell("headed")).toContain("has-right");
    expect(shell("plain")).not.toContain("has-right");
  } finally {
    rmSync(site, { recursive: true, force: true });
  }
});

// A link in an embed is drawn as a chat app draws a shared one: the page's
// title, description and picture, the picture copied into the site. A page
// that gives none, or a fetch that fails, leaves the plain card. Served from
// here, so the test needs no network.
test.skipIf(!hugo)("an embed's link shows the page's title, description and picture, from the site's oEmbed address when it has one", async () => {
  const png = await Bun.file(join(root, "testing/static/images/path.png")).bytes();
  const server = Bun.serve({
    port: 0,
    fetch(req) {
      const path = new URL(req.url).pathname;
      if (path === "/talk") {
        return new Response(
          `<html><head><title>Fallback</title><meta content="The talk &amp; its slides" property="og:title">` +
          `<meta name='description' content='Forty slides on walking home.'><meta property="og:image" content="/pic.png"></head><body>Hi</body></html>`,
          { headers: { "Content-Type": "text/html; charset=utf-8" } },
        );
      }
      if (path === "/titled") return new Response("<html><head><title>Only a title</title></head></html>", { headers: { "Content-Type": "text/html" } });
      // A site that turns away a request for the page, as Reddit does, and
      // answers at its oEmbed address instead.
      if (path.startsWith("/walls/")) return new Response("go away", { status: 403 });
      if (path === "/oembed") {
        const asked = new URL(req.url).searchParams;
        if (asked.get("format") !== "json" || !asked.get("url")?.includes("/walls/")) return new Response("bad", { status: 400 });
        return Response.json({ type: "rich", title: "Behind a wall", author_name: "A. Writer", thumbnail_url: "/pic.png" });
      }
      if (path === "/pic.png") return new Response(png, { headers: { "Content-Type": "image/png" } });
      return new Response("not here", { status: 404 });
    },
  });
  const at = `http://127.0.0.1:${server.port}`;
  const site = mkdtempSync(join(tmpdir(), "rubric-hugo-embed-"));
  try {
    writeFileSync(
      join(site, "hugo.toml"),
      readFileSync(join(root, "testing/hugo.toml"), "utf8").replace(/^themesDir = .*$/m, `themesDir = ${JSON.stringify(join(root, "catalogs"))}`) +
        // Hugo fetches from no IP address unless a site allows it.
        `\n[security.http]\nurls = ["^http://127\\\\.0\\\\.0\\\\.1:"]\n`,
    );
    mkdirSync(join(site, "content/posts"), { recursive: true });
    // The site's own registry, in place of the catalog's, naming the stand-in.
    mkdirSync(join(site, "data"));
    writeFileSync(join(site, "data/oembed.json"), JSON.stringify([
      { provider_name: "Walls", provider_url: at, endpoints: [{ schemes: [`${at}/walls/*`], url: `${at}/oembed` }] },
    ]));
    writeFileSync(
      join(site, "content/posts/p.md"),
      ["---", "title: P", "---", "",
        `{{< embed >}}\n${at}/walls/post\n{{< /embed >}}`,
        `{{< embed >}}\n${at}/talk\n{{< /embed >}}`,
        `{{< embed >}}\n${at}/titled\n{{< /embed >}}`,
        `{{< embed >}}\n${at}/gone\n{{< /embed >}}`,
      ].join("\n\n"),
    );
    const build = Bun.spawn([hugo!, "--quiet", ...siteArgs(site), "-d", join(site, "public"), "--cacheDir", join(site, "cache")], { stderr: "pipe" });
    await build.exited;
    expect(await new Response(build.stderr).text()).toBe("");
    const html = readFileSync(join(site, "public/posts/p/index.html"), "utf8");
    const walled = html.split(`<a class="part-embed-card`).slice(1);
    expect(walled).toHaveLength(4);
    expect(walled[0]).toContain(`<span class="part-embed-title">Behind a wall</span>`);
    expect(walled[0]).toContain(`<span class="part-embed-description">By A. Writer</span>`);
    expect(walled[0]).toContain(`<img class="part-embed-image"`);
    const cards = walled.slice(1);
    expect(cards[0]).toContain(`<span class="part-embed-title">The talk &amp; its slides</span>`);
    expect(cards[0]).toContain(`<span class="part-embed-description">Forty slides on walking home.</span>`);
    expect(cards[0]).toMatch(/<img class="part-embed-image" src="\/pic_[^"]+\.png" width="\d+" height="\d+"/);
    expect(cards[1]).toContain(`<span class="part-embed-title">Only a title</span>`);
    expect(cards[1]).not.toContain("<img");
    expect(cards[2]).toContain(`<span class="part-embed-url">${at}/gone</span>`);
    expect(cards[2]).not.toContain("part-embed-title");
  } finally {
    server.stop(true);
    rmSync(site, { recursive: true, force: true });
  }
});


// A variant of a catalog part: drawn by its own name, with the setting it
// adds and its CSS, beside the part itself, which the skin still draws its
// own way.
test.skipIf(!hugo)("a variant is drawn by its own name beside its part, which the skin still draws", async () => {
  const { catalogFiles, readOwn, writeHugoTree } = await import("../src/parts.ts");
  const { loadCatalog } = await import("../src/core/index.ts");
  const site = mkdtempSync(join(tmpdir(), "rubric-hugo-variant-"));
  try {
    writeFileSync(
      join(site, "hugo.toml"),
      readFileSync(join(root, "testing/hugo.toml"), "utf8")
        .replace(/^themesDir = .*$/m, `themesDir = ${JSON.stringify(join(root, "catalogs"))}`)
        .replace(/^theme = "(?!universal).*"$/m, `theme = "blowfish"`),
    );
    const files = catalogFiles(join(root, "catalogs/universal"), "callout")!;
    const dir = join(site, "parts/callout--torn");
    mkdirSync(dir, { recursive: true });
    const yaml = files.yaml.replace(/^name: .*$/m, "name: callout--torn").replace(/^settings:\n/m, "settings:\n  edge:\n    type: choice\n    default: plain\n    values:\n      plain: a straight edge\n      torn: a torn edge\n");
    writeFileSync(join(dir, "part.yaml"), yaml);
    writeFileSync(join(dir, "part.html"), `<aside class="part part-callout--torn edge-{{ .s.edge }} kind-{{ .s.kind }}">{{ .inner }}</aside>\n`);
    writeFileSync(join(dir, "part.css"), `.part-callout--torn { outline: 1px dashed var(--rule); }\n`);
    const catalog = await loadCatalog(join(root, "catalogs/universal/catalog.yaml"));
    const { own, problems } = readOwn(site, catalog);
    expect(problems).toEqual([]);
    await writeHugoTree(site, own);
    mkdirSync(join(site, "content/posts"), { recursive: true });
    writeFileSync(join(site, "content/posts/p.md"), `---\ntitle: P\n---\n\n{{< callout--torn kind="tip" edge="torn" >}}\nHello.\n{{< /callout--torn >}}\n\n{{< callout kind="tip" >}}\nPlain.\n{{< /callout >}}\n`);
    const build = Bun.spawnSync([hugo!, "--quiet", ...siteArgs(site), "-d", join(site, "public")]);
    expect(build.stderr.toString()).toBe("");
    expect(build.exitCode).toBe(0);
    const html = readFileSync(join(site, "public/posts/p/index.html"), "utf8");
    expect(html).toContain(`class="part part-callout--torn edge-torn kind-tip"`);
    // The part itself is the skin's drawing still, with no label of the catalog's.
    expect(html).toContain(`class="part part-callout kind-tip"`);
    expect(html).not.toContain("part-callout-label");
    const sheet = /href="\/(css\/[^"]+\.css)"/.exec(html)![1]!;
    expect(readFileSync(join(site, "public", sheet), "utf8")).toMatch(/\.part-callout--torn\s*\{\s*outline/);
  } finally {
    rmSync(site, { recursive: true, force: true });
  }
});

// A post's own cover drawn where the frame has none (page.html) brings the cover's CSS with it,
// so it is cropped and sized as a framed cover is. It reads `cover` only, and is not drawn
// where the frame places a cover.
test.skipIf(!hugo)("the fallback cover loads the cover's CSS and reads cover, not image", () => {
  const site = mkdtempSync(join(tmpdir(), "rubric-hugo-cover-"));
  const build = (frame: unknown[]) => {
    rmSync(join(site, "public"), { recursive: true, force: true });
    mkdirSync(join(site, "content/rubric-frame"), { recursive: true });
    writeFileSync(join(site, "content/rubric-frame/index.md"), JSON.stringify({ title: "Frame", build: { render: "never", list: "never" }, frame, theme: { name: "paper" } }));
    const b = Bun.spawnSync([hugo!, "--quiet", ...siteArgs(site), "-d", join(site, "public")]);
    expect(b.stderr.toString()).toBe("");
    expect(b.exitCode).toBe(0);
  };
  const page = (slug: string) => readFileSync(join(site, `public/posts/${slug}/index.html`), "utf8");
  const css = (html: string) => {
    const href = /<link rel="stylesheet" href="([^"]+)"/.exec(html)![1]!;
    return readFileSync(join(site, "public", href), "utf8");
  };
  try {
    writeFileSync(
      join(site, "hugo.toml"),
      readFileSync(join(root, "testing/hugo.toml"), "utf8").replace(/^themesDir = .*$/m, `themesDir = ${JSON.stringify(join(root, "catalogs"))}`),
    );
    mkdirSync(join(site, "content/posts"), { recursive: true });
    writeFileSync(join(site, "content/posts/coast.md"), "---\ntitle: Coast\ndate: 2026-06-12\ncover: /images/coast.png\n---\n\nWalk.\n");
    writeFileSync(join(site, "content/posts/plain.md"), "---\ntitle: Plain\ndate: 2026-06-11\nimage: /images/coast.png\n---\n\nWalk.\n");

    build([]);
    const coast = page("coast");
    expect(coast).toContain("part-cover");
    expect(css(coast).includes(".part-cover img")).toBe(true);
    const plain = page("plain");
    expect(plain).not.toContain("part-cover");

    // With a cover in the frame, the page draws that one only.
    build([{ part: "cover", settings: {} }]);
    expect(page("coast").match(/class="part part-cover"/g)?.length).toBe(1);
  } finally {
    rmSync(site, { recursive: true, force: true });
  }
});

// The parts catalog 16 adds, from their blocks: a verse keeps its lines and
// indents, a dialogue sides its voices, a profile takes its photo from the
// block, a review sets the good beside the bad, a compare brings its slider
// and script, a series lists its posts in order on posts in it only, and
// to-top is drawn on every kind of page.
test.skipIf(!hugo)("verse, dialogue, profile, review, compare, series and to-top draw from their blocks", () => {
  const site = mkdtempSync(join(tmpdir(), "rubric-hugo-v16-"));
  try {
    writeFileSync(
      join(site, "hugo.toml"),
      readFileSync(join(root, "testing/hugo.toml"), "utf8").replace(/^themesDir = .*$/m, `themesDir = ${JSON.stringify(join(root, "catalogs"))}`),
    );
    mkdirSync(join(site, "content/posts"), { recursive: true });
    mkdirSync(join(site, "content/rubric-frame"), { recursive: true });
    writeFileSync(join(site, "content/rubric-frame/index.md"), JSON.stringify({ title: "f", build: { render: "never", list: "never" }, frame: [{ part: "series", settings: {} }, { part: "to-top", settings: {} }], theme: { name: "paper" } }));
    writeFileSync(join(site, "content/posts/one.md"), "---\ntitle: One\ndate: 2026-01-01\nseries: Walks\n---\n\nOne.\n");
    writeFileSync(join(site, "content/posts/three.md"), "---\ntitle: Three\ndate: 2026-03-01\nseries: [Walks]\n---\n\nThree.\n");
    // An empty series list is no series, and breaks no build.
    writeFileSync(join(site, "content/posts/none.md"), "---\ntitle: None\ndate: 2026-05-01\nseries: []\n---\n\nNone.\n");
    writeFileSync(join(site, "content/posts/alone.md"), "---\ntitle: Alone\ndate: 2026-04-01\nseries: Elsewhere\n---\n\nAlone.\n");
    writeFileSync(join(site, "content/about.md"), "---\ntitle: About\n---\n\nAbout.\n");
    writeFileSync(
      join(site, "content/posts/two.md"),
      ["---", "title: Two", "date: 2026-02-01", "series: Walks", "---", "",
        "{{< verse >}}\n  The first line,\n      set in,\n  *back* out.\n\n  A second verse.\n  - a dash,\n  1984. a year.\n{{< /verse >}}",
        "{{< dialogue style=\"bubbles\" >}}\n**Ruth:** Where?\n\n**Sam**: Here.\n\nSam: Still here.\n\nRuth: And now?\n\nThey walked on.\n\nRuth: Yes.\n{{< /dialogue >}}",
        "{{< profile >}}\n![Ana](/images/ana.jpg)\n\n## Ana\n\nWrites.\n{{< /profile >}}",
        "{{< review >}}\n## A boot\n\n**4 out of 5**\n\n### Good\n\n- Dry\n\n### Bad\n\n- Heavy\n{{< /review >}}",
        "{{< compare >}}\n![Before](/images/a.jpg)\n![After](/images/b.jpg)\n\nThe lock.\n{{< /compare >}}",
      ].join("\n\n"),
    );
    const build = Bun.spawnSync([hugo!, "--quiet", ...siteArgs(site), "-d", join(site, "public")]);
    expect(build.stderr.toString()).toBe("");
    const html = readFileSync(join(site, "public/posts/two/index.html"), "utf8");

    const verse = html.slice(html.indexOf("part-verse"), html.indexOf("part-dialogue"));
    expect(verse.match(/<p>/g)?.length).toBe(2);
    expect(verse.match(/class="part-verse-line"/g)?.length).toBe(6);
    // A line that starts as a Markdown list would stays a line of the verse.
    expect(verse).not.toMatch(/<(ul|ol|li)\b/);
    expect(verse).toContain(`<span class="part-verse-line">- a dash,</span>`);
    expect(verse).toContain(`<span class="part-verse-line">1984. a year.</span>`);
    expect(verse).toContain(`style="--indent: 4">set in,`);
    expect(verse).toContain("<em>back</em> out.");

    // A line by the voice before it is marked so; a stage direction between
    // two lines by one voice ends the run.
    expect([...html.matchAll(/part-dialogue-line side-(a|b)( same-voice)?"><span class="part-dialogue-name">(\w+)/g)].map((m) => `${m[3]}:${m[1]}${m[2] ? "+" : ""}`))
      .toEqual(["Ruth:a", "Sam:b", "Sam:b+", "Ruth:a", "Ruth:a"]);
    expect(html).toMatch(/<p>They walked on\.<\/p>\s*<div class="part-dialogue-line side-a">/);

    const profile = html.slice(html.indexOf("part-profile"), html.indexOf("part-review"));
    expect(profile).toContain(`class="part-profile-photo" src="/images/ana.jpg"`);
    expect(profile.match(/<img/g)?.length).toBe(1);

    const review = html.slice(html.indexOf("part part-review"), html.indexOf("part part-compare"));
    expect(review.indexOf("A boot")).toBeLessThan(review.indexOf(`class="part-review-score">4 out of 5`));
    expect(review).toMatch(/class="part-review-good"><h3[^>]*>Good.*?<li>Dry<\/li>/s);
    expect(review).toMatch(/class="part-review-bad"><h3[^>]*>Bad.*?<li>Heavy<\/li>/s);

    expect(html).toMatch(/<div class="part-compare-before"><img src="\/images\/a\.jpg" alt="Before"/);
    expect(html).toMatch(/<div class="part-compare-after"><img src="\/images\/b\.jpg" alt="After"/);
    expect(html).toMatch(/<input class="part-compare-range" type="range"[^>]*hidden>/);
    expect(html).toMatch(/<figcaption><p>The lock\.<\/p><\/figcaption>/);
    expect(html).toMatch(/<script src="\/js\/parts\/compare[^"]*\.js"/);

    const series = (slug: string) => {
      const page = readFileSync(join(site, `public/${slug}/index.html`), "utf8");
      const nav = /<nav class="part part-series"[\s\S]*?<\/nav>/.exec(page)?.[0];
      return { page, nav };
    };
    const two = series("posts/two").nav!;
    expect([...two.matchAll(/<li[^>]*>(?:<a [^>]*>)?(\w+)/g)].map((m) => m[1])).toEqual(["One", "Two", "Three"]);
    expect(two).toMatch(/<li aria-current="page">Two<\/li>/);
    expect(series("posts/alone").nav).toBeUndefined();
    expect(series("posts/none").nav).toBeUndefined();
    const about = series("about");
    expect(about.nav).toBeUndefined();
    expect(about.page).toContain(`class="part part-to-top" href="#top"`);
  } finally {
    rmSync(site, { recursive: true, force: true });
  }
});

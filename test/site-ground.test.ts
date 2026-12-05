// Sitting 26 (the ground): hidden fallbacks, unknown-hide diagnostics,
// post-list -> posts compatibility, card covers, and rubric/frame + frameEdit.

import { afterAll, describe, expect, test } from "bun:test";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { PassThrough } from "node:stream";
import { pathToFileURL } from "node:url";
import { createProtocolConnection, StreamMessageReader, StreamMessageWriter } from "vscode-languageserver/node";
import { buildSite } from "../src/build.ts";
import { fixesFor, loadCatalog, preprocess, type Catalog } from "../src/core/index.ts";
import { hugoPath } from "../src/hugo.ts";
import { newSite } from "../src/new-site.ts";
import { type SiteFrame } from "../src/server/frame.ts";
import { openSiteServer } from "../src/server/main.ts";
import { openSite } from "../src/site.ts";

const repo = join(import.meta.dir, "..");
const tmp = mkdtempSync(join(tmpdir(), "rubric-ground-"));
afterAll(() => rmSync(tmp, { recursive: true, force: true }));

describe("hidden fallbacks in Hugo", () => {
  test.skipIf(!hugoPath())("hiding header, footer, post-meta, tags and cover removes both framed parts and fallbacks", async () => {
    const root = join(tmp, "hide-fallbacks");
    newSite(root);
    // Test with an empty rubric.md (fallbacks only) AND with framed parts on.
    for (const [label, rubric] of [
      ["empty-frame", "::: theme paper\n"],
      ["framed", [
        "::: theme paper",
        "::: header",
        "- [Posts](/posts/)",
        ":::",
        "::: footer",
        "- [RSS](/index.xml)",
        ":::",
        "::: post-meta",
        "::: tags",
        "::: cover",
        "",
      ].join("\n")],
    ] as const) {
      writeFileSync(join(root, "rubric.md"), rubric);
      writeFileSync(
        join(root, "pages/posts/shown.md"),
        '---\ntitle: Shown\ndate: 2026-11-10\ntags: [cooking]\ncover: /images/pot.jpg\n---\n\nBody.\n',
      );
      writeFileSync(
        join(root, "pages/posts/hidden.md"),
        '---\ntitle: Hidden\ndate: 2026-11-10\ntags: [cooking]\ncover: /images/pot.jpg\nhide: [header, footer, post-meta, tags, cover]\n---\n\nBody.\n',
      );
      expect(await buildSite(await openSite(root), { say: () => {} }), label).toMatchObject({ out: join(root, "public") });

      const shown = readFileSync(join(root, "public/posts/shown/index.html"), "utf8");
      const hidden = readFileSync(join(root, "public/posts/hidden/index.html"), "utf8");

      // Shown page has all five (either framed or fallback).
      expect(/part-header|class="?masthead"?/.test(shown), `${label}: shown header`).toBe(true);
      expect(/part-footer|class="?site-footer"?/.test(shown), `${label}: shown footer`).toBe(true);
      expect(/class="?byline"?|part-post-meta/.test(shown), `${label}: shown post-meta`).toBe(true);
      expect(/class="?tags"?|part-tags/.test(shown), `${label}: shown tags`).toBe(true);
      expect(shown.includes("part-cover"), `${label}: shown cover`).toBe(true);

      // Hidden page has NONE of the five — neither framed part nor fallback.
      expect(hidden, `${label}: hidden part-header`).not.toContain("part-header");
      expect(hidden, `${label}: hidden masthead`).not.toMatch(/class="?masthead"?/);
      expect(hidden, `${label}: hidden part-footer`).not.toContain("part-footer");
      expect(hidden, `${label}: hidden site-footer`).not.toMatch(/class="?site-footer"?/);
      expect(hidden, `${label}: hidden byline`).not.toContain("byline");
      expect(hidden, `${label}: hidden part-post-meta`).not.toContain("part-post-meta");
      expect(hidden, `${label}: hidden tags fallback`).not.toMatch(/class="?tags"?/);
      expect(hidden, `${label}: hidden part-tags`).not.toContain("part-tags");
      expect(hidden, `${label}: hidden cover`).not.toContain("part-cover");
    }
  });
});

describe("unknown-hide diagnostic", () => {
  test("underlines unknown names in YAML inline, YAML block, and TOML hide lists and offers a close fix", async () => {
    const catalog = await loadCatalog(join(repo, "catalogs/universal/catalog.yaml"));

    const inline = "---\ntitle: Post\nhide: [header, hedaer, quote]\n---\n\nHello.\n";
    const out1 = preprocess(inline, catalog, undefined, "writing");
    const diags1 = out1.diagnostics.filter((d) => d.code === "unknown-hide");
    expect(diags1).toHaveLength(2);
    expect(inline.split("\n")[diags1[0]!.line]!.slice(diags1[0]!.start, diags1[0]!.end)).toBe("hedaer");
    expect(inline.split("\n")[diags1[1]!.line]!.slice(diags1[1]!.start, diags1[1]!.end)).toBe("quote");

    const fix = fixesFor(inline, catalog, "writing", diags1[0]!).find((f) => f.preferred);
    expect(fix?.title).toBe("Use header");
    expect(fix?.edit.newText).toBe("header");

    const block = "---\ntitle: Post\nhide:\n  - footer\n  - \"bogus\"\n---\n\nHello.\n";
    const out2 = preprocess(block, catalog, undefined, "writing");
    const diags2 = out2.diagnostics.filter((d) => d.code === "unknown-hide");
    expect(diags2).toHaveLength(1);
    expect(diags2[0]!.line).toBe(4);
    expect(block.split("\n")[diags2[0]!.line]!.slice(diags2[0]!.start, diags2[0]!.end)).toBe("bogus");

    const toml = '+++\ntitle = "Post"\nhide = ["tags", "not-a-part"]\n+++\n\nHello.\n';
    const out3 = preprocess(toml, catalog, undefined, "writing");
    const diags3 = out3.diagnostics.filter((d) => d.code === "unknown-hide");
    expect(diags3).toHaveLength(1);
    expect(diags3[0]!.line).toBe(2);
    expect(toml.split("\n")[diags3[0]!.line]!.slice(diags3[0]!.start, diags3[0]!.end)).toBe("not-a-part");
  });
});

describe("post-list alias and card covers", () => {
  test.skipIf(!hugoPath())("post-list still draws as posts, and cards draw a post's cover only when it has one", async () => {
    const root = join(tmp, "posts-and-covers");
    newSite(root);
    writeFileSync(
      join(root, "pages/posts/with-cover.md"),
      '---\ntitle: With Cover\ndate: 2026-11-12\ncover: /images/soup.jpg\n---\n\nA warm bowl of soup.\n',
    );
    writeFileSync(
      join(root, "pages/posts/no-cover.md"),
      '---\ntitle: No Cover\ndate: 2026-11-11\n---\n\nJust words on a page.\n',
    );
    writeFileSync(
      join(root, "pages/legacy.md"),
      '---\ntitle: Legacy List\n---\n\n::: post-list style=cards\n',
    );
    writeFileSync(
      join(root, "pages/_index.md"),
      '---\ntitle: Home\n---\n\n::: posts style=cards\n',
    );

    const site = await openSite(root);
    expect(site.catalog.version).toBe((await loadCatalog(join(repo, "catalogs/universal/catalog.yaml"))).version);
    expect(Object.hasOwn(site.catalog.parts, "posts")).toBe(true);
    expect(Object.hasOwn(site.catalog.parts, "post-list")).toBe(false);

    // Preprocessor maps post-list -> posts with zero diagnostics.
    const pre = preprocess("::: post-list style=cards count=2\n", site.catalog);
    expect(pre.diagnostics).toEqual([]);
    expect(pre.content).toBe('{{< posts style="cards" count="2" />}}\n');

    expect(await buildSite(site, { say: () => {} })).toMatchObject({ out: join(root, "public") });
    const legacyHtml = readFileSync(join(root, "public/legacy/index.html"), "utf8");
    const homeHtml = readFileSync(join(root, "public/index.html"), "utf8");

    for (const html of [legacyHtml, homeHtml]) {
      expect(html).toContain("part-posts");
      expect(html).toContain("post-list style-cards");
      // Covered card draws its cover image; uncovered card does not.
      const items = [...html.matchAll(/<li[^>]*>([\s\S]*?)<\/li>/g)].map((m) => m[1]!);
      const covered = items.find((li) => li.includes("With Cover"));
      const uncovered = items.find((li) => li.includes("No Cover"));
      expect(covered).toBeDefined();
      expect(uncovered).toBeDefined();
      expect(covered).toMatch(/class="?post-list-cover"?/);
      expect(covered).toContain("images/soup.jpg");
      expect(uncovered).not.toContain("post-list-cover");
    }
  });
});

describe("rubric/frame and rubric/frameEdit", () => {
  test("reads open text or disk, edits on/off/settings/links, switches headers, and preserves comments and typed blocks byte for byte", async () => {
    const root = join(tmp, "frame-lsp");
    newSite(root);
    const initialRubric = [
      "::: theme paper",
      "",
      "<!-- site note kept byte for byte -->",
      "",
      "::: header",
      "- [About](/about/)",
      "- [Posts](/posts/)",
      ":::",
      "",
      "::: a sidebar on the left",
      "### Typed block",
      "Kept verbatim.",
      ":::",
      "",
      "::: footer",
      "- [RSS](/index.xml)",
      ":::",
      "",
    ].join("\n");
    writeFileSync(join(root, "rubric.md"), initialRubric);

    const server = await openSiteServer(root, { stub: true });
    // Register a custom header part (`for: header`) in the loaded catalog to test switching headers.
    const base: Catalog = server.workspace.site.catalog;
    server.workspace.site.catalog = {
      ...base,
      parts: {
        ...base.parts,
        "tab-header": {
          description: "A header with tabs.",
          place: "site",
          children: true,
          body: "- [Posts](/posts/)\n",
          script: false,
          settings: {
            sticky: {
              type: "choice",
              default: "scrolls",
              values: { scrolls: "scrolls away", stays: "stays on top" },
            },
          },
          origin: "site",
          for: "header",
        },
      },
    };

    const toServer = new PassThrough();
    const fromServer = new PassThrough();
    const attached = server.attach(toServer, fromServer);
    const client = createProtocolConnection(new StreamMessageReader(fromServer), new StreamMessageWriter(toServer));
    client.listen();

    try {
      await client.sendRequest("initialize", { processId: null, rootUri: pathToFileURL(root).href, capabilities: {} });
      await client.sendNotification("initialized", {});

      // 1. rubric/frame reads from disk when rubric.md is not open.
      const diskFrame = await client.sendRequest<SiteFrame>("rubric/frame", {});
      expect(diskFrame.uri).toBe(pathToFileURL(join(root, "rubric.md")).href);
      expect(diskFrame.links).toEqual([
        { label: "About", url: "/about/" },
        { label: "Posts", url: "/posts/" },
      ]);
      const header = diskFrame.page.find((p) => p.name === "header")!;
      expect(header).toMatchObject({ label: "Header", group: "page", on: true, holdsWriting: true, line: 4, close: 7 });
      const tabHeader = diskFrame.page.find((p) => p.name === "tab-header")!;
      expect(tabHeader).toMatchObject({ label: "Tab header", group: "page", on: false, holdsWriting: true, own: true, for: "header" });
      expect(diskFrame.page.find((p) => p.name === "theme-switch")?.label).toBe("Light and dark");
      expect(diskFrame.post.find((p) => p.name === "post-meta")?.label).toBe("Date");
      expect(diskFrame.post.find((p) => p.name === "pager")?.label).toBe("Next and previous");

      // 2. Turn an empty part ON (breadcrumbs) and a writing part ON (banner) — writes nothing to disk.
      const withCrumbs = await client.sendRequest<{ text: string }>("rubric/frameEdit", { part: "breadcrumbs", on: true });
      expect(withCrumbs.text).toBe(`${initialRubric}\n::: breadcrumbs\n`);
      expect(readFileSync(join(root, "rubric.md"), "utf8")).toBe(initialRubric);

      const withBanner = await client.sendRequest<{ text: string }>("rubric/frameEdit", { part: "banner", on: true });
      expect(withBanner.text).toContain("::: banner\nA short notice. [Read more](#)\n:::");
      expect(withBanner.text.startsWith(initialRubric)).toBe(true);

      // 3. Turn footer OFF — keeps comment, header, and typed block byte for byte.
      const withoutFooter = await client.sendRequest<{ text: string }>("rubric/frameEdit", { part: "footer", on: false });
      expect(withoutFooter.text).not.toContain("::: footer");
      expect(withoutFooter.text).toContain("<!-- site note kept byte for byte -->");
      expect(withoutFooter.text).toContain("::: a sidebar on the left\n### Typed block\nKept verbatim.\n:::");

      // 4. Open rubric.md with unsaved text; rubric/frame and frameEdit read the open buffer, not disk.
      const rubricUri = pathToFileURL(join(root, "rubric.md")).href;
      await client.sendNotification("textDocument/didOpen", {
        textDocument: { uri: rubricUri, languageId: "markdown", version: 1, text: withBanner.text },
      });
      await new Promise((r) => setTimeout(r, 40));

      const openFrame = await client.sendRequest<SiteFrame>("rubric/frame", {});
      expect(openFrame.page.find((p) => p.name === "banner")?.on).toBe(true);

      // 5. Setting change on header (sticky=stays), then back to default (scrolls) drops it.
      const sticky = await client.sendRequest<{ text: string }>("rubric/frameEdit", { part: "header", settings: { sticky: "stays" } });
      expect(sticky.text).toContain("::: header sticky=stays\n- [About](/about/)\n- [Posts](/posts/)\n:::");
      expect(sticky.text).toContain("<!-- site note kept byte for byte -->");
      expect(sticky.text).toContain("::: a sidebar on the left\n### Typed block\nKept verbatim.\n:::");

      await client.sendNotification("textDocument/didChange", {
        textDocument: { uri: rubricUri, version: 2 },
        contentChanges: [{ text: sticky.text }],
      });
      const backScrolls = await client.sendRequest<{ text: string }>("rubric/frameEdit", { part: "header", settings: { sticky: "scrolls" } });
      expect(backScrolls.text).toContain("::: header\n- [About](/about/)\n- [Posts](/posts/)\n:::");

      // 6. Update header links.
      const relinked = await client.sendRequest<{ text: string }>("rubric/frameEdit", {
        part: "header",
        links: [
          { label: "About", url: "/about/" },
          { label: "Cooking", url: "/tags/cooking/" },
          { label: "Posts", url: "/posts/" },
        ],
      });
      expect(relinked.text).toContain("::: header sticky=stays\n- [About](/about/)\n- [Cooking](/tags/cooking/)\n- [Posts](/posts/)\n:::");
      expect(relinked.text).toContain("<!-- site note kept byte for byte -->");
      expect(relinked.text).toContain("::: a sidebar on the left\n### Typed block\nKept verbatim.\n:::");

      // 7. Switch from built-in `header` to custom `tab-header` (`for: header`) — moves links and turns `header` off.
      await client.sendNotification("textDocument/didChange", {
        textDocument: { uri: rubricUri, version: 3 },
        contentChanges: [{ text: relinked.text }],
      });
      const switched = await client.sendRequest<{ text: string }>("rubric/frameEdit", { part: "tab-header", on: true });
      expect(switched.text).not.toContain("::: header");
      expect(switched.text).toContain("::: tab-header\n- [About](/about/)\n- [Cooking](/tags/cooking/)\n- [Posts](/posts/)\n:::");
      expect(switched.text).toContain("<!-- site note kept byte for byte -->");
      expect(switched.text).toContain("::: a sidebar on the left\n### Typed block\nKept verbatim.\n:::");

      // 8. Switch back from `tab-header` to built-in `header` — moves links back and turns `tab-header` off.
      await client.sendNotification("textDocument/didChange", {
        textDocument: { uri: rubricUri, version: 4 },
        contentChanges: [{ text: switched.text }],
      });
      const switchedBack = await client.sendRequest<{ text: string }>("rubric/frameEdit", { part: "header", on: true });
      expect(switchedBack.text).not.toContain("::: tab-header");
      expect(switchedBack.text).toContain("::: header\n- [About](/about/)\n- [Cooking](/tags/cooking/)\n- [Posts](/posts/)\n:::");
      expect(switchedBack.text).toContain("<!-- site note kept byte for byte -->");
      expect(switchedBack.text).toContain("::: a sidebar on the left\n### Typed block\nKept verbatim.\n:::");

      // Disk was never touched by any frameEdit call.
      expect(readFileSync(join(root, "rubric.md"), "utf8")).toBe(initialRubric);
      expect(existsSync(join(root, "rubric.md"))).toBe(true);
    } finally {
      await client.sendNotification("rubric/leave", {});
      await client.sendNotification("exit", {});
      toServer.end();
      await attached;
      server.dispose();
    }
  });
});

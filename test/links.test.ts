// The link check shared by the editor and Publish (src/core/links.ts), and
// the published header leaving out links with nothing behind them.

import { expect, test } from "bun:test";
import { accepts, classifyLink, dropHeaderLinks, fixesFor, linkProblems, makeRoutes, parseCatalog, scan, scanLinks, type RoutePage } from "../src/core/index.ts";

const catalog = parseCatalog("name: x\nversion: 1\nparts:\n  footer:\n    description: d\n    place: site\n    children: true\n");
const urls = (text: string) => scanLinks(text, scan(text, catalog).code).map((l) => l.url);

test("links are found outside front matter, code, pictures and directive lines", () => {
  const text = [
    "---",
    "title: '[Not](/front/)'",
    "---",
    "A [walk](/posts/walk/) and [a (nested) [label]](/about/ \"Title\").",
    "`[code](/code/)` and ``[more `code`](/more/)`` but [after](/after/).",
    "![picture](/images/walk.jpg) and \\[escaped](/escaped/).",
    "[![badge](/b.svg)](/linked/)",
    "```",
    "[fenced](/fenced/)",
    "```",
    "::: button url=[x](/directive/)",
    "[ref]: <dumbbunny.io/path>",
    "[^1]: [foot](/foot/)",
    "<a href=\"/raw/\">raw</a> <https://auto.link>",
  ].join("\n");
  expect(urls(text)).toEqual(["/posts/walk/", "/about/", "/after/", "/linked/", "dumbbunny.io/path", "/foot/"]);
});

test("a link's span is its address only, inside <…> when written so", () => {
  const text = "See [it](<dumbbunny.io>) and [that](walk.md).";
  const [first] = scanLinks(text, new Set());
  expect(text.slice(first!.start, first!.end)).toBe("dumbbunny.io");
  const [ref] = scanLinks("[r]: <dumbbunny.io>", new Set());
  expect("[r]: <dumbbunny.io>".slice(ref!.start, ref!.end)).toBe("dumbbunny.io");
});

test("bare domains are told from files and relative paths", () => {
  for (const d of ["dumbbunny.io", "sub.example.com/path", "www.foo.md", "Example.COM?x=1"]) expect(classifyLink(d).kind).toBe("bare-domain");
  for (const f of ["walk.md", "photo.jpg", "notes.pdf", "archive.zip", "../x/", "index.html", "script.sh", "#top", "mailto:a@b.co", "tel:+1", "//cdn.example.com/x", "https://dumbbunny.io"]) {
    expect(classifyLink(f).kind).toBe("skip");
  }
  expect(classifyLink("/about/")).toEqual({ kind: "site", path: "/about/" });
});

const page = (rel: string, url: string, extra: Partial<RoutePage> = {}): RoutePage => ({ rel, uri: `file:///s/pages/${rel}`, url, aliases: [], draft: false, tags: [], ...extra });
const pages = [
  page("_index.md", "/"),
  page("about.md", "/about/", { aliases: ["/old-about/"] }),
  page("posts/walk.md", "/posts/walk/", { tags: ["water"] }),
  page("posts/plan.md", "/posts/plan/", { draft: true, tags: ["plans"] }),
  page("notes/one.md", "/notes/one/"),
];
const none = () => false;

test("the site answers its pages, lists, feeds, aliases and static files", () => {
  const r = makeRoutes(pages, { publish: false });
  for (const ok of ["/", "/About", "/about/#team", "/old-about/", "/posts/", "/posts/page/2/", "/posts/index.xml", "/index.xml", "/tags/", "/tags/water/", "/tags/plans/", "/tags/water/page/3/", "/notes/", "/sitemap.xml", "/robots.txt", "/categories/anything/"]) {
    expect(accepts(r, ok, none)).toBe(true);
  }
  for (const bad of ["/aboot/", "/tags/fire/", "/drafts/", "/posts/walk/extra/"]) expect(accepts(r, bad, none)).toBe(false);
  expect(accepts(r, "/files/route.pdf", (p) => p === "/files/route.pdf")).toBe(true);
  expect(accepts(r, "/docs/", (p) => p === "/docs/index.html")).toBe(true);
  expect(accepts(makeRoutes(pages, { publish: false, unchecked: true }), "/aboot/", none)).toBe(true);
});

test("published, a draft and the lists only it fills are gone", () => {
  const published = makeRoutes(pages, { publish: true });
  expect(accepts(published, "/posts/plan/", none)).toBe(false);
  expect(accepts(published, "/tags/plans/", none)).toBe(false);
  expect(accepts(published, "/tags/water/", none)).toBe(true);
  const allDrafts = makeRoutes([page("_index.md", "/"), page("posts/plan.md", "/posts/plan/", { draft: true, tags: ["plans"] })], { publish: true });
  expect(accepts(allDrafts, "/posts/", none)).toBe(false);
  expect(accepts(allDrafts, "/tags/", none)).toBe(false);
  const included = makeRoutes(pages, { publish: true, include: "file:///s/pages/posts/plan.md" });
  expect(accepts(included, "/posts/plan/", none)).toBe(true);
});

test("link problems: nothing there, a draft from a published page, and a missing https://", () => {
  const routes = makeRoutes(pages, { publish: false });
  const text = "[a](/aboot/) [b](/posts/plan/) [c](dumbbunny.io) [d](/about/)";
  const codes = (draft: boolean) => linkProblems(text, new Set(), { routes, hasFile: none, draft }).map((d) => [d.code, text.slice(d.start, d.end)]);
  expect(codes(false)).toEqual([["broken-link", "/aboot/"], ["draft-link", "/posts/plan/"], ["bare-domain", "dumbbunny.io"]]);
  expect(codes(true).map((c) => c[0])).toEqual(["broken-link", "bare-domain"]);
  // A draft at a dotted address, linked without its last slash, is still a draft.
  const dotted = makeRoutes([...pages, page("notes/v1.2.md", "/notes/v1.2/", { draft: true })], { publish: false });
  expect(linkProblems("[v](/notes/v1.2)", new Set(), { routes: dotted, hasFile: none, draft: false }).map((d) => d.code)).toEqual(["draft-link"]);
  // rubric.md's header: a draft is left out when published, so never noted; published, no site link is.
  const header = new Set([0]);
  expect(linkProblems(text, new Set(), { routes, hasFile: none, draft: false, header }).map((d) => d.code)).toEqual(["broken-link", "bare-domain"]);
  expect(linkProblems(text, new Set(), { routes, hasFile: none, draft: false, header, publish: true }).map((d) => d.code)).toEqual(["bare-domain"]);
});

test("the fix for a bare domain puts https:// before it", () => {
  const text = "Go to [it](<dumbbunny.io>).";
  const [d] = linkProblems(text, new Set(), { routes: makeRoutes([], { publish: false }), hasFile: none, draft: false });
  const [fix] = fixesFor(text, catalog, "writing", d!);
  const e = fix!.edit;
  expect(text.slice(0, e.startChar) + e.newText + text.slice(e.endChar)).toBe("Go to [it](<https://dumbbunny.io>).");
});

test("the published header leaves out links the keep test refuses, with what hangs under them", () => {
  const body = "- [About](/about/)\n- [Plans](/plans/)\n  - [Sub](/plans/sub/)\n- [Out](https://x.io)";
  const keep = (url: string) => !url.startsWith("/plans");
  const [header, custom, footer] = dropHeaderLinks(
    [
      { part: "header", settings: {}, body },
      { part: "my-header", family: "header", settings: {}, body },
      { part: "footer", settings: {}, body },
    ],
    keep,
  );
  expect(header!.body).toBe("- [About](/about/)\n- [Out](https://x.io)");
  expect(custom!.body).toBe(header!.body);
  expect(footer!.body).toBe(body);
});

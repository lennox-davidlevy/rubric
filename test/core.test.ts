import { describe, expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { buildQuestions, CatalogError, formatPlain, liveContent, loadCatalog, parseCatalog, parsePlain, preprocess, refineQuestions, scan, settingsOf, validatePlain, withOwn } from "../src/core/index.ts";

const sliceYaml = readFileSync(join(import.meta.dir, "../catalogs/slice/catalog.yaml"), "utf8");
const slice = parseCatalog(sliceYaml);

describe("parsePlain", () => {
  test("a part with settings, bare and quoted", () => {
    const form = parsePlain(`quote size=large cite="J. R. R. Tolkien"`, 4)!;
    expect(form.part).toBe("quote");
    expect(form.partSpan).toEqual({ start: 4, end: 9 });
    expect(form.settings.map((s) => [s.key, s.value])).toEqual([["size", "large"], ["cite", "J. R. R. Tolkien"]]);
    expect(form.settings[1]!.valueSpan).toEqual({ start: 26, end: 44 });
  });

  test("an empty quoted value is a value", () => {
    expect(parsePlain(`quote cite=""`)!.settings[0]!.value).toBe("");
  });

  test.each([
    ["callout warning"],
    ["a quote from the book"],
    [`quote cite="never closed`],
    ["quote size="],
    ["quote =large"],
    ["Quote size=large"],
    ["quote Size=large"],
    [""],
  ])("%p is not plain form", (text) => {
    expect(parsePlain(text)).toBeUndefined();
  });

  test("formatPlain quotes only what needs it", () => {
    expect(formatPlain(parsePlain(`quote cite="Tolkien" size=large note="two words"`)!)).toBe(`quote cite=Tolkien size=large note="two words"`);
  });
});

describe("parseCatalog", () => {
  test("the slice catalog", () => {
    expect(slice.name).toBe("slice");
    expect(Object.keys(slice.parts)).toEqual(["section", "quote", "callout"]);
    expect(slice.parts.section!.settings.shadow).toMatchObject({ type: "level", default: "none" });
    expect(slice.parts.section!.place).toBe("writing");
  });

  test("a part's place and starter body", () => {
    const c = parseCatalog("name: x\nversion: 1\nparts:\n  header: { description: d, place: site, body: \"- [Posts](/posts/)\\n\" }\n  quote: { description: d }\n");
    expect(c.parts.header).toMatchObject({ place: "site", body: "- [Posts](/posts/)\n" });
    expect(c.parts.quote!.place).toBe("writing");
    expect(c.parts.quote!.body).toBeUndefined();
  });

  test("the universal catalog", async () => {
    const u = await loadCatalog(join(import.meta.dir, "../catalogs/universal/catalog.yaml"));
    // A part with no place is in the writing; the frame's parts are the site's.
    expect(u.parts.quote?.place).toBe("writing");
    expect(u.parts.glossary?.place).toBe("writing");
    expect(u.parts.header?.place).toBe("site");
    expect(u.parts["reading-progress"]?.place).toBe("site");
  });

  test.each([
    ["no parts", "name: x\nversion: 1\nparts: {}\n", "parts must name at least one part"],
    ["bad version", "name: x\nversion: one\nparts: { a: { description: d } }\n", "version"],
    ["bad part name", "name: x\nversion: 1\nparts: { Big: { description: d } }\n", "parts.Big"],
    ["unknown type", "name: x\nversion: 1\nparts: { a: { description: d, settings: { s: { type: color } } } }\n", "parts.a.settings.s.type"],
    ["default not a value", "name: x\nversion: 1\nparts: { a: { description: d, settings: { s: { type: choice, default: c, values: { a: x, b: y } } } } }\n", "parts.a.settings.s.default"],
    ["bad place", "name: x\nversion: 1\nparts: { a: { description: d, place: page } }\n", "parts.a.place must be writing or site"],
    ["one value", "name: x\nversion: 1\nparts: { a: { description: d, settings: { s: { type: choice, values: { a: x } } } } }\n", "at least two"],
  ])("%s", (_, yaml, message) => {
    expect(() => parseCatalog(yaml)).toThrow(CatalogError);
    expect(() => parseCatalog(yaml)).toThrow(message);
  });
});

describe("preprocess", () => {
  const withDivider = parseCatalog(
    sliceYaml + "  divider:\n    description: A line across the page between two runs of prose.\n    children: false\n",
  );

  test("a directive inside a part that takes no children is left as text", () => {
    const src = "::: divider\n::: callout\ninside\n:::\n:::\n";
    const out = preprocess(src, withDivider);
    expect(out.entries.map((e) => [e.plain, e.placed, e.reason])).toEqual([
      ["divider", true, undefined],
      ["callout", false, "no-children"],
    ]);
    expect(out.diagnostics.map((d) => [d.line, d.code])).toEqual([[1, "no-children"]]);
    expect(out.content).toBe("{{< divider >}}\n::: callout\ninside\n:::\n{{< /divider >}}\n");
  });

  test("CRLF line endings are kept", () => {
    const out = preprocess("intro\r\n::: callout\r\nbody\r\n:::\r\n", slice);
    expect(out.content).toBe("intro\r\n{{< callout >}}\r\nbody\r\n{{< /callout >}}\r\n");
  });

  test("a page with no trailing newline keeps none", () => {
    expect(preprocess("::: callout\nbody\n:::", slice).content).toBe("{{< callout >}}\nbody\n{{< /callout >}}");
  });

  test("an unclosed front matter is not front matter", () => {
    const out = preprocess("---\n::: callout\nbody\n:::\n", slice);
    expect(out.entries[0]!.placed).toBe(true);
  });
});

describe("scan", () => {
  const kind = (line: string) => {
    const [d] = scan(`${line}\n:::\n`, slice).directives;
    return `${d!.kind}${d!.problems.map((p) => ` ${p.code}`).join("")}`;
  };

  test("a plain form being typed is never words, so never sent to Jev", () => {
    expect(kind("::: q")).toBe("plain unfinished-part");
    expect(kind("::: quot")).toBe("plain unfinished-part");
    expect(kind("::: quote size=")).toBe("plain unfinished-setting");
    expect(kind("::: quote size=large ci")).toBe("plain unfinished-setting");
  });

  test("words that start with a part name are still words", () => {
    expect(kind("::: quote from the book")).toBe("words");
    expect(kind("::: a raise")).toBe("words");
    expect(kind("::: callout")).toBe("plain");
  });
});

describe("a variant the site no longer has", () => {
  const base = parseCatalog(readFileSync(join(import.meta.dir, "../catalogs/universal/catalog.yaml"), "utf8"));
  const quote = base.parts.quote!;
  const withIvy = withOwn(base, { "quote--ivy": { ...quote, variant: "quote", origin: "site", everywhere: true, description: "ivy" } });

  test("draws as the part itself, even beside a variant every line draws", () => {
    const out = preprocess("::: quote variant=torn\nSaid.\n:::\n", withIvy);
    expect(out.content).toContain("{{< quote >}}");
    expect(out.diagnostics.map((d) => d.code)).toEqual(["gone-variant"]);
  });

  test("given twice beside a real one, is a mistake and does not draw", () => {
    const out = preprocess("::: quote variant=ivy variant=torn\nSaid.\n:::\n", withIvy);
    expect(out.diagnostics.map((d) => d.code)).toEqual(["duplicate-setting"]);
    expect(out.content).not.toContain("{{<");
  });
});

describe("settings a variant adds", () => {
  const base = parseCatalog(readFileSync(join(import.meta.dir, "../catalogs/universal/catalog.yaml"), "utf8"));
  const quote = base.parts.quote!;
  const wear = { type: "choice" as const, default: "new", values: { new: "barely used", "very-old": "worn through" } };
  const worn = { ...quote, settings: { ...quote.settings, wear }, variant: "quote", origin: "site" as const, description: "worn" };
  const codes = (line: string, catalog = withOwn(base, { "quote--worn": worn })) =>
    validatePlain(parsePlain(line)!, catalog, 0).map((d) => d.code);

  test("are the line's when it asks for the variant, and only then", () => {
    expect(codes("quote variant=worn wear=very-old")).toEqual([]);
    expect(codes("quote variant=worn wear=gone")).toEqual(["value-not-allowed"]);
    expect(codes("quote wear=very-old")).toEqual(["unknown-setting"]);
  });

  test("are every line's when the variant is everywhere, but not a plain line's", () => {
    const everywhere = withOwn(base, { "quote--worn": { ...worn, everywhere: true } });
    expect(codes("quote wear=very-old", everywhere)).toEqual([]);
    expect(codes("quote variant=plain wear=very-old", everywhere)).toEqual(["unknown-setting"]);
  });

  test("are never the part's, so Jev is not asked about them", () => {
    const catalog = withOwn(base, { "quote--worn": { ...worn, everywhere: true } });
    expect(Object.keys(catalog.parts)).not.toContain("quote--worn");
    expect(settingsOf(catalog, "quote")).not.toHaveProperty("wear");
    expect(JSON.stringify([buildQuestions(catalog), refineQuestions(catalog, "quote")])).not.toContain("wear");
  });

  test("a variant take drawn on its line in the part's place lends its settings", () => {
    const take = { ...worn, origin: "draft" as const };
    const catalog = withOwn(base, { "quote--worn": take });
    expect(Object.keys(catalog.parts)).not.toContain("quote--worn");
    const text = "::: quote wear=very-old : worn\nSaid.\n:::\n";
    const drawAs = (_: unknown, form: ReturnType<typeof parsePlain> & {}) => ({ ...form, part: "quote--worn" });
    const out = preprocess(text, catalog, undefined, "writing", drawAs);
    expect(out.diagnostics.map((d) => d.code)).toEqual([]);
    expect(out.content).toContain(`{{< quote--worn wear="very-old" >}}`);
    expect(preprocess(text, catalog).diagnostics.map((d) => d.code)).toEqual(["unknown-setting"]);
  });
});

describe("the live preview while a drawn block drafts again", () => {
  const base = parseCatalog(readFileSync(join(import.meta.dir, "../catalogs/universal/catalog.yaml"), "utf8"));
  const text = "Before.\n\n::: quote\nSaid.\n:::\n\n::: divider\n\nAfter.\n";
  const live = (busy?: (line: number) => boolean) => liveContent(text, preprocess(text, base), base, undefined, busy && ((d) => busy(d.line)));

  test("dims the block between two markers, and only that block", () => {
    const lines = live((l) => l === 2).split("\n");
    const open = lines.indexOf("{{< rubric-busy >}}");
    const end = lines.indexOf(`{{< rubric-busy "end" >}}`);
    expect(open).toBeGreaterThan(-1);
    expect(lines.slice(open, end).join("\n")).toContain("{{< quote >}}");
    expect(lines.slice(open, end).join("\n")).toContain("{{< /quote >}}");
    expect(lines.slice(end).join("\n")).toContain("divider");
    expect(lines.filter((l) => l.startsWith("{{< rubric-busy"))).toHaveLength(2);
  });

  test("closes around a part with nothing inside", () => {
    const lines = live((l) => l === 6).split("\n");
    const open = lines.indexOf("{{< rubric-busy >}}");
    expect(lines.slice(open).join("\n")).toMatch(/rubric-busy >\}\}\n\n\{\{< divider \/>\}\}\n\n\{\{< rubric-busy "end" >\}\}/);
  });

  test("leaves the page as it was once nothing drafts", () => {
    expect(live(() => false)).toBe(live());
    expect(live()).not.toContain("rubric-busy");
  });
});

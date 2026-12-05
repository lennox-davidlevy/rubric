// The probe lines for catalog 16's new parts (probe/universal-v16.yaml) are
// sent to Jev only when asked for (scripts/probe.ts). Read here with no call:
// every line must be one probe.ts accepts, its answer a line the catalog
// takes at its place, and every new part and every pair it is probed against
// must have lines, or a paid run would measure less than it says.

import { expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { parse } from "yaml";
import { atPlace, loadCatalog, parsePlain, validatePlain, type Place } from "../src/core/index.ts";

const root = join(import.meta.dir, "..");
type Line = { directive: string; want: string; place?: Place; also_ok?: string[] };
const lines = parse(readFileSync(join(root, "probe/universal-v16.yaml"), "utf8")) as Line[];
const catalog = await loadCatalog(join(root, "catalogs/universal/catalog.yaml"));

test("each v16 probe line is a part the catalog takes at its place", () => {
  for (const l of lines) {
    expect(Object.keys(l).filter((k) => !["directive", "want", "place", "nearest", "also_ok"].includes(k))).toEqual([]);
    const at = atPlace(catalog, l.place ?? "writing");
    for (const want of [l.want, ...(l.also_ok ?? [])]) {
      const form = parsePlain(want);
      expect(form?.part).toBeDefined();
      expect(validatePlain(form!, at, 0).map((d) => `${l.directive}: ${d.message}`)).toEqual([]);
    }
  }
});

test("each new part and each part it is probed against has lines", () => {
  const wanted = new Set(lines.map((l) => parsePlain(l.want)!.part));
  const pairs = [
    ["profile", "hero"], ["profile", "people"], ["profile", "testimonial"], ["dialogue", "quote"],
    ["review", "stats"], ["review", "testimonial"], ["review", "pricing"], ["compare", "gallery"],
    ["compare", "columns"], ["series", "related"], ["series", "pager"], ["verse", "quote"], ["to-top", "to-top"],
  ];
  for (const [a, b] of pairs) expect([a, wanted.has(a!), b, wanted.has(b!)]).toEqual([a, true, b, true]);
});

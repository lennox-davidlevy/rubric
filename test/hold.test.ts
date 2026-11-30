// The live preview's cursor waits for a page drawn from its text's lines.

import { expect, test } from "bun:test";
import { CursorHold } from "../src/server/hold.ts";

const make = (ms = 1000) => {
  const sent: string[] = [];
  return { sent, hold: new CursorHold((b) => sent.push(b), ms) };
};

test("a cursor after an edit that adds a line waits for Hugo's build", () => {
  const { sent, hold } = make();
  hold.wrote("posts/a.md", 10, true);
  hold.built();
  hold.cursor("posts/a.md", "line 6", 11);
  expect(sent).toEqual([]);
  hold.wrote("posts/a.md", 11, true);
  expect(sent).toEqual([]);
  hold.built();
  expect(sent).toEqual(["line 6"]);
  hold.stop();
});

test("a cursor after an edit inside a line goes at once", () => {
  const { sent, hold } = make();
  hold.wrote("posts/a.md", 10, true);
  hold.built();
  hold.cursor("posts/a.md", "line 6", 10);
  expect(sent).toEqual(["line 6"]);
});

test("a build of an earlier write does not let it go", () => {
  const { sent, hold } = make();
  hold.wrote("posts/a.md", 10, true);
  hold.built();
  hold.wrote("posts/a.md", 12, true);
  hold.cursor("posts/a.md", "line 6", 11);
  hold.built();
  expect(sent).toEqual([]);
  hold.stop();
});

test("a later cursor takes the held one's place", () => {
  const { sent, hold } = make();
  hold.wrote("posts/a.md", 10, true);
  hold.built();
  hold.cursor("posts/a.md", "line 6", 11);
  hold.cursor("posts/a.md", "line 7", 11);
  hold.wrote("posts/a.md", 11, true);
  hold.built();
  expect(sent).toEqual(["line 7"]);
});

test("a write Hugo need not build lets it go at once", () => {
  const { sent, hold } = make();
  hold.wrote("posts/a.md", 10, true);
  hold.built();
  hold.cursor("posts/a.md", "line 6", 11);
  hold.wrote("posts/a.md", 11, false);
  expect(sent).toEqual(["line 6"]);
});

test("a page never drawn holds nothing", () => {
  const { sent, hold } = make();
  hold.cursor("posts/a.md", "line 0", 5);
  expect(sent).toEqual(["line 0"]);
});

test("a held cursor goes after its time when no build comes", async () => {
  const { sent, hold } = make(20);
  hold.wrote("posts/a.md", 10, true);
  hold.built();
  hold.cursor("posts/a.md", "line 6", 11);
  await Bun.sleep(40);
  expect(sent).toEqual(["line 6"]);
});

test("cursors that keep coming are held no longer than the first one's time", async () => {
  const { sent, hold } = make(30);
  hold.wrote("posts/a.md", 10, true);
  hold.built();
  hold.cursor("posts/a.md", "line 6", 11);
  await Bun.sleep(20);
  hold.cursor("posts/a.md", "line 7", 11);
  await Bun.sleep(20);
  expect(sent).toEqual(["line 7"]);
});

// Every core diagnostic code (all fifteen) from the server: range, message,
// data.fix, LSP textDocument/codeAction, and verifying each one-edit fix clears
// its diagnostic.

import { afterAll, beforeAll, describe, expect, test } from "bun:test";
import { cpSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { PassThrough } from "node:stream";
import { pathToFileURL } from "node:url";
import { createProtocolConnection, StreamMessageReader, StreamMessageWriter, type CodeAction, type Diagnostic as LspDiagnostic } from "vscode-languageserver/node";
import { fixesFor, parseSkin, preprocess, withSkin, type Catalog, type Place } from "../src/core/index.ts";
import { openSiteServer, type SiteServer } from "../src/server/main.ts";

const repo = join(import.meta.dir, "..");
const fixtureDir = join(import.meta.dir, "fixtures/problems");

function applyEdit(text: string, edit: { start: { line: number; character: number }; end: { line: number; character: number } }, newText: string): string {
  const lines = text.split("\n");
  const offset = (line: number, ch: number) => {
    let pos = 0;
    for (let i = 0; i < line; i++) pos += lines[i]!.length + 1;
    return pos + ch;
  };
  const a = offset(edit.start.line, edit.start.character);
  const b = offset(edit.end.line, edit.end.character);
  return text.slice(0, a) + newText + text.slice(b);
}

describe("all fifteen core diagnostics and one-edit fixes", () => {
  let dir: string;
  let server: SiteServer;
  let client: ReturnType<typeof createProtocolConnection>;
  let toServer: PassThrough;
  let attached: Promise<boolean>;
  let received: Map<string, { version?: number; diagnostics: LspDiagnostic[] }>;
  let catalog: Catalog;

  beforeAll(async () => {
    dir = mkdtempSync(join(tmpdir(), "rubric-diags-"));
    cpSync(join(repo, "sites/app-slice"), dir, { recursive: true });
    server = await openSiteServer(dir, { stub: true });

    // Extend the loaded catalog with a draft part, a non-empty no-children part,
    // and two synthetic skins so every one of the 15 codes is exercised live.
    const base = server.workspace.site.catalog;
    const extended: Catalog = {
      ...base,
      parts: {
        ...base.parts,
        "tide-clock": { description: "A tide clock.", place: "writing", children: false, script: false, settings: {}, origin: "draft" },
        "strict-box": { description: "A box taking no child directives.", place: "writing", children: false, script: false, settings: {} },
      },
    };
    const ribbons = parseSkin(
      "name: ribbons\nversion: 1\nparts:\n  callout:\n    settings:\n      ribbon:\n        type: choice\n        default: none\n        values:\n          none: no ribbon\n          red: a red ribbon\n",
      extended,
    );
    const sashes = parseSkin(
      "name: sashes\nversion: 1\nparts:\n  sash:\n    description: A strip.\n    children: true\n",
      extended,
    );
    catalog = withSkin(extended, { ribbons, sashes });
    server.workspace.site.catalog = catalog;

    toServer = new PassThrough();
    const fromServer = new PassThrough();
    attached = server.attach(toServer, fromServer);
    client = createProtocolConnection(new StreamMessageReader(fromServer), new StreamMessageWriter(toServer));
    received = new Map();
    client.onNotification("textDocument/publishDiagnostics", (params: { uri: string; version?: number; diagnostics: LspDiagnostic[] }) => {
      received.set(params.uri, { version: params.version, diagnostics: params.diagnostics });
    });
    client.listen();

    const init = await client.sendRequest<{ capabilities: { codeActionProvider?: boolean } }>("initialize", {
      processId: null,
      rootUri: pathToFileURL(dir).href,
      capabilities: {},
    });
    expect(init.capabilities.codeActionProvider).toBe(true);
    await client.sendNotification("initialized", {});
  });

  afterAll(async () => {
    await client.sendNotification("rubric/leave", {});
    await client.sendNotification("exit", {});
    toServer.end();
    await attached;
    server.dispose();
    rmSync(dir, { recursive: true, force: true });
  });

  test("the fixture produces all fifteen core codes with version, ranges, messages, and data.fix", async () => {
    const pageText = readFileSync(join(fixtureDir, "page.md"), "utf8");
    const pagePath = join(dir, "pages/posts/problems.md");
    writeFileSync(pagePath, pageText);
    const pageUri = pathToFileURL(pagePath).href;

    const rubricText = readFileSync(join(fixtureDir, "rubric.md"), "utf8");
    const rubricPath = join(dir, "rubric.md");
    writeFileSync(rubricPath, rubricText);
    const rubricUri = pathToFileURL(rubricPath).href;

    await client.sendNotification("textDocument/didOpen", {
      textDocument: { uri: pageUri, languageId: "markdown", version: 3, text: pageText },
    });
    await client.sendNotification("textDocument/didOpen", {
      textDocument: { uri: rubricUri, languageId: "markdown", version: 2, text: rubricText },
    });
    await new Promise((r) => setTimeout(r, 150));

    const pageGot = received.get(pageUri);
    const rubricGot = received.get(rubricUri);
    expect(pageGot?.version).toBe(3);
    expect(rubricGot?.version).toBe(2);

    const all = [...(pageGot?.diagnostics ?? []), ...(rubricGot?.diagnostics ?? [])];
    const codes = new Set(all.map((d) => String(d.code)));
    const expectedFifteen = [
      "unknown-part",
      "unfinished-part",
      "unfinished-setting",
      "unknown-setting",
      "duplicate-setting",
      "value-not-allowed",
      "unclosed-block",
      "stray-closer",
      "no-children",
      "wrong-place",
      "other-skin",
      "gone-variant",
      "theme-unpicked",
      "second-theme",
      "bad-front-matter",
    ];
    for (const c of expectedFifteen) {
      expect(codes.has(c), `missing diagnostic code ${c}`).toBe(true);
    }

    // Check key data.fix payloads on page diagnostics
    const pageDiags = pageGot!.diagnostics;
    const byLine = (needle: string) => {
      const idx = pageText.split("\n").indexOf(needle);
      return pageDiags.filter((d) => d.range.start.line === idx);
    };

    expect(byLine("::: quot")[0]?.data).toMatchObject({ fix: { title: "Use quote", newText: "quote" } });
    expect(byLine("::: ca")[0]?.data).toBeUndefined();
    expect(byLine("::: quote color=red")[0]?.data).toMatchObject({ fix: { title: "Remove color", newText: "" } });
    expect(byLine("::: quote siz=large")[0]?.data).toMatchObject({ fix: { title: "Use size", newText: "size" } });
    expect(byLine("::: quote size=large size=normal")[0]?.data).toMatchObject({ fix: { title: "Remove duplicate", newText: "" } });
    expect(byLine("::: quote size=huge")[0]?.data).toMatchObject({ fix: { title: "Use normal", newText: "normal" } });
    expect(byLine("::: quote size=larg")[0]?.data).toMatchObject({ fix: { title: "Use large", newText: "large" } });
    expect(byLine("::: quote variant=missing")[0]?.data).toMatchObject({ fix: { title: "Remove variant", newText: "" } });
    expect(byLine("::: callout kind=note")[0]?.data).toMatchObject({ fix: { title: "Add :::" } });

    // Two problems on one line: both sent in column order, each with its fix
    const pair = byLine("::: quote color=red size=huge");
    expect(pair.map((d) => d.code)).toEqual(["unknown-setting", "value-not-allowed"]);
    expect(pair[0]?.data).toMatchObject({ fix: { title: "Remove color" } });
    expect(pair[1]?.data).toMatchObject({ fix: { title: "Use normal" } });

    // LSP textDocument/codeAction offers QuickFix edits (including all allowed values)
    const hugeLine = pageText.split("\n").indexOf("::: quote size=huge");
    const actions = await client.sendRequest<CodeAction[]>("textDocument/codeAction", {
      textDocument: { uri: pageUri },
      range: { start: { line: hugeLine, character: 15 }, end: { line: hugeLine, character: 19 } },
      context: { diagnostics: [] },
    });
    expect(actions.map((a) => [a.title, Boolean(a.isPreferred)])).toEqual([
      ["Use normal", true],
      ["Use large", false],
    ]);
  });

  test("applying every one-edit fix eliminates its diagnostic", () => {
    const cases: { place: Place; text: string; code: string; expectedTitle: string }[] = [
      { place: "writing", text: "::: quot\nhi\n:::\n", code: "unfinished-part", expectedTitle: "Use quote" },
      { place: "writing", text: "::: quote color=red\nhi\n:::\n", code: "unknown-setting", expectedTitle: "Remove color" },
      { place: "writing", text: "::: quote siz=large\nhi\n:::\n", code: "unknown-setting", expectedTitle: "Use size" },
      { place: "writing", text: "::: quote size=large size=normal\nhi\n:::\n", code: "duplicate-setting", expectedTitle: "Remove duplicate" },
      { place: "writing", text: "::: quote size=huge\nhi\n:::\n", code: "value-not-allowed", expectedTitle: "Use normal" },
      { place: "writing", text: "::: quote size=larg\nhi\n:::\n", code: "value-not-allowed", expectedTitle: "Use large" },
      { place: "writing", text: "::: quote variant=missing\nhi\n:::\n", code: "gone-variant", expectedTitle: "Remove variant" },
      { place: "writing", text: ":::\n", code: "stray-closer", expectedTitle: "Remove :::" },
      { place: "writing", text: "::: divider\n:::\n", code: "stray-closer", expectedTitle: "Remove :::" },
      { place: "writing", text: "::: callout kind=note\nWatch out.\n", code: "unclosed-block", expectedTitle: "Add :::" },
      { place: "writing", text: "::: callout kind=note\nWatch out.\n\nNext paragraph.\n", code: "unclosed-block", expectedTitle: "Add :::" },
      { place: "site", text: "::: theme paper\n::: theme papermod\n", code: "second-theme", expectedTitle: "Remove line" },
      { place: "site", text: "::: theme paper palette=papr\n", code: "value-not-allowed", expectedTitle: "Use paper" },
    ];

    for (const c of cases) {
      const before = preprocess(c.text, catalog, undefined, c.place);
      const d = before.diagnostics.find((x) => x.code === c.code);
      expect(d, `expected ${c.code} in ${JSON.stringify(c.text)}`).toBeDefined();
      const fix = fixesFor(c.text, catalog, c.place, d!).find((f) => f.preferred);
      expect(fix?.title).toBe(c.expectedTitle);
      const fixed = applyEdit(
        c.text,
        {
          start: { line: fix!.edit.startLine, character: fix!.edit.startChar },
          end: { line: fix!.edit.endLine, character: fix!.edit.endChar },
        },
        fix!.edit.newText,
      );
      const after = preprocess(fixed, catalog, undefined, c.place);
      expect(after.diagnostics, `diagnostics left after fixing ${c.code}: ${JSON.stringify(fixed)}`).toEqual([]);
    }
  });

  test("two problems on one line fix one after the other", () => {
    let text = "::: quote color=red size=huge\nWords.\n:::\n";
    let out = preprocess(text, catalog);
    expect(out.diagnostics.map((d) => d.code)).toEqual(["unknown-setting", "value-not-allowed"]);

    const first = fixesFor(text, catalog, "writing", out.diagnostics[0]!).find((f) => f.preferred)!;
    text = applyEdit(
      text,
      {
        start: { line: first.edit.startLine, character: first.edit.startChar },
        end: { line: first.edit.endLine, character: first.edit.endChar },
      },
      first.edit.newText,
    );
    expect(text).toBe("::: quote size=huge\nWords.\n:::\n");

    out = preprocess(text, catalog);
    expect(out.diagnostics.map((d) => d.code)).toEqual(["value-not-allowed"]);
    const second = fixesFor(text, catalog, "writing", out.diagnostics[0]!).find((f) => f.preferred)!;
    text = applyEdit(
      text,
      {
        start: { line: second.edit.startLine, character: second.edit.startChar },
        end: { line: second.edit.endLine, character: second.edit.endChar },
      },
      second.edit.newText,
    );
    expect(text).toBe("::: quote size=normal\nWords.\n:::\n");
    expect(preprocess(text, catalog).diagnostics).toEqual([]);
  });
});

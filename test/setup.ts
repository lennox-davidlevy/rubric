// Every test run gets a config folder of its own, removed when it ends: the
// shared theme shelf ($XDG_CONFIG_HOME/rubric/themes) and anything else a
// test might write there never reach the writer's ~/.config/rubric.
import { afterAll } from "bun:test";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

const config = mkdtempSync(join(tmpdir(), "rubric-test-config-"));
process.env.XDG_CONFIG_HOME = config;
afterAll(() => rmSync(config, { recursive: true, force: true }));

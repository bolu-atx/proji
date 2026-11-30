// Shared by the tests of the full local Jira (scripts/e2e/fixtures/jira-full.json). Every number below is
// worked out by hand from that fixture: its top-level "note" says where each case is. NONE OF THIS HAS BEEN RUN.

import { expect } from "nsh/test";
import { type E2eApp } from "./common";

/** What a first sync of jira-full.json saves: 115 hand-written issues in the scope (71 in APP, 26 in OPS, 15 in TEAM, 3 in LAB)
 * plus 258 generated ones in OPS (300 made, 42 closed long ago) are 355 issues (APP has 71). TEAM (15 issues) and LAB (3) are synced too: 373 issues in 4 projects. WEB-1 and APP-10 are
 * context issues, so there are 375 rows. The fixture has 37 links (60032 has a stub for one end; 60033 to 60037 are TEAM's). */
export const FULL_ISSUES = 373;
export const FULL_PROJECTS = 4;
export const FULL_CONTEXT = 2;
export const FULL_ROWS = 375;
export const FULL_LINKS = 37;

/** The issue ID of a key of the fixture: APP-n is 20000+n, OPS-10nn is 300nn, WEB-n is 40000+n. */
export function id(key: string): string {
  const [project, number] = key.split("-");
  const n = Number(number);
  if (project === "APP") return String(20000 + n);
  if (project === "OPS") return String(30000 + n - 1000);
  if (project === "WEB") return String(40000 + n);
  throw new Error(`not a key of the fixture: ${key}`);
}

/** The IDs of the rows of these keys. */
export const ids = (keys: readonly string[]) => keys.map(id);

/** This Mac's local calendar day, `offset` days from today: what the fixture's `@date+N` gives
 * (`mock_times.py`, local day, not the UTC day). */
export function day(offset: number): string {
  const now = new Date();
  now.setDate(now.getDate() + offset);
  const month = String(now.getMonth() + 1).padStart(2, "0");
  const date = String(now.getDate()).padStart(2, "0");
  return `${now.getFullYear()}-${month}-${date}`;
}

/** Opens the filter menu, chooses a label (the search narrows the long list first) and closes the menu.
 * `count` is the number of issues that have the label in the whole view. Waits until the view says how
 * many match. */
export async function filterByLabel(app: E2eApp, label: string, count: number) {
  await app.keyboard.press("f");
  await app.waitFor("id:filter-types");
  await app.press("label:Label");
  await app.waitFor("id:filter-choices");
  await app.type("id:filter-choices", label);
  // The narrowed choices arrive from Rust after the keystrokes settle: wait for the row before
  // pressing it. (A long list only draws the rows near the viewport, so the row is missing until then.)
  await app.waitFor(`label:${label}, ${count} ${count === 1 ? "issue" : "issues"}`, { timeout: 30000 });
  await app.press(`label:${label}, ${count} ${count === 1 ? "issue" : "issues"}`);
  await app.waitUntil(() => app.texts().includes(`${count} of ${FULL_ISSUES} issues`), { timeout: 30000 });
  await app.keyboard.press("escape");
  await app.keyboard.press("escape");
  await app.keyboard.press("escape");
  await app.waitUntil(() => !app.shows("id:filter-types"));
}

/** Expects exactly these rows (of `candidates`), top to bottom. */
export function expectRows(app: E2eApp, candidates: readonly string[], expected: readonly string[]) {
  const shown = candidates
    .filter((rowId) => app.shows(`id:row:${rowId}`))
    .sort((a, b) => (app.layout(`id:row:${a}`)?.y ?? 0) - (app.layout(`id:row:${b}`)?.y ?? 0));
  expect(shown).toEqual([...expected]);
}

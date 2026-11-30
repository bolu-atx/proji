// Blocked, blocking and unknown markers, the marker of a closed parent, and the Blocked filter (story 4.5),
// with a stand-in for Rust (the real rules are tested in ext/jira/tests/views_blockers.rs). NONE OF THESE TESTS
// HAS BEEN RUN. They check what TSX owns: each marker with its tooltip and its accessible name, the room in a
// row (labels hide before markers), the closed-parent marker, and the filter by keyboard and by mouse with its
// chip and its saved choices. Every sentence is made up by the stand-in (`sample-blocks.ts`).

import { expect, test } from "nsh/test";
import type { ViewQuery } from "jira";

import { SAMPLES } from "./sample-data";
import { createStandInClient as createStandIn, type StandInClient } from "./bridge-client";
import { openList as openListDriver, type ListOptions } from "./test-driver";

const openList = (options: Omit<ListOptions, "stand" | "check"> & { stand?: StandInClient } = {}) =>
  openListDriver({ ...options, stand: options.stand ?? createStandIn() });

const TREE = { "issues.view": "all", "issues.layout.all": "tree" };
const STATUS = { "issues.view": "all", "issues.layout.all": "status" };
const last = <T,>(list: readonly T[]) => list[list.length - 1]!;
const BLOCKED = "blocked:blocked";

test("a blocked row shows its icon, the count of open blockers, a tooltip with the keys and the same words in its name", async () => {
  const { app } = await openList({ storage: TREE });
  const tip = "2 open blockers. Blocked by APP-151 and OPS-31";
  expect(app.shows("id:blocked:160")).toBe(true);
  expect(app.accessibility("id:blocked:160")?.label).toBe(tip);
  expect(app.accessibility("id:row:160")?.label).toContain(`${tip}.`);
  await app.hover("id:blocked:160");
  await app.waitFor("id:blocked:160:tip");
  expect(app.texts()).toContain(tip);
  expect(app.texts()).toContain("2"); // the count shows as text, not only as an icon
});

test("a row that blocks unfinished work shows a different icon and count, and the keys", async () => {
  const { app } = await openList({ storage: TREE });
  expect(app.accessibility("id:blocking:144")?.label).toBe("Blocks APP-151");
  expect(app.accessibility("id:row:144")?.label).toContain("Blocks APP-151.");
  expect(app.shows("id:blocked:144")).toBe(false);
  await app.hover("id:blocking:144");
  await app.waitFor("id:blocking:144:tip");
  // Blocked and blocking together: APP-151 is blocked by 144 and blocks 160.
  expect(app.shows("id:blocked:151")).toBe(true);
  expect(app.shows("id:blocking:151")).toBe(true);
  expect(app.shows("id:unknown:151")).toBe(false);
});

test("an unknown blocked state has its own marker and words, and is never shown as clear", async () => {
  const { app } = await openList({ storage: TREE });
  expect(app.shows("id:unknown:115")).toBe(true);
  expect(app.shows("id:blocked:115")).toBe(false);
  expect(app.accessibility("id:unknown:115")?.label).toBe("It is not known whether an issue that is not saved is done");
  expect(app.accessibility("id:row:115")?.label).toContain("It is not known whether");
});

test("a done issue with an open blocker shows no marker, and a row whose blockers are all done shows none", async () => {
  const { app } = await openList({ storage: TREE });
  expect(app.shows("id:row:120")).toBe(true);
  for (const kind of ["blocked", "unknown", "blocking"]) expect(app.shows(`id:${kind}:120`)).toBe(false);
  for (const kind of ["blocked", "unknown", "blocking", "below"]) expect(app.shows(`id:${kind}:133`)).toBe(false);
});

test("the status layout shows the same markers, and its group headers show none", async () => {
  const { app } = await openList({ storage: STATUS });
  for (const id of ["blocked:160", "blocking:144", "unknown:115", "blocked:151"]) expect(app.shows(`id:${id}`)).toBe(true);
  expect(app.shows("id:below:status:new:To Do")).toBe(false);
  expect(app.accessibility("id:row:status:new:To Do")?.label).toMatch(/^To Do, \d+ issues, expanded$/);
});

test("a marker fits the 36 point row and sits inside it, left of the date column", async () => {
  const { app } = await openList({ storage: TREE, width: 1280, height: 800 });
  const row = app.layout("id:row:160")!;
  const mark = app.layout("id:blocked:160")!;
  expect(row.height).toBe(36);
  expect(mark.height).toBeLessThanOrEqual(36);
  expect(mark.y).toBeGreaterThanOrEqual(row.y);
  expect(mark.y + mark.height).toBeLessThanOrEqual(row.y + row.height);
  expect(mark.x + mark.width).toBeLessThanOrEqual(row.x + row.width);
  // Two rows with markers have them in the same column (right-aligned in one slot).
  const other = app.layout("id:blocked:151")!;
  expect(Math.abs(other.x + other.width - (mark.x + mark.width))).toBeLessThanOrEqual(1);
});

test("labels hide before markers when the main area is narrow", async () => {
  const wide = await openList({ storage: STATUS, width: 1280, height: 800 });
  expect(wide.app.texts()).toContain("ui"); // APP-160 has the label ui
  expect(wide.app.shows("id:blocked:160")).toBe(true);
  const narrow = await openList({ storage: STATUS, width: 1000, height: 640 });
  expect(narrow.app.shows("id:row:160")).toBe(true);
  expect(narrow.app.texts()).not.toContain("ui");
  expect(narrow.app.shows("id:blocked:160")).toBe(true);
  expect(narrow.app.shows("id:blocking:144")).toBe(true);
});

test("a closed parent says how many issues below it are blocked, and an open parent does not", async () => {
  const { app } = await openList({ storage: { ...TREE, "issues.closed.all": JSON.stringify(["100"]) } });
  expect(app.shows("id:below:100")).toBe(true);
  expect(app.accessibility("id:below:100")?.label).toBe("1 issue below is blocked");
  expect(app.accessibility("id:row:100")?.label).toContain("1 issue below is blocked.");
  // It is not the marker of a blocked issue: the parent itself is not blocked.
  expect(app.shows("id:blocked:100")).toBe(false);
  await app.hover("id:below:100");
  await app.waitFor("id:below:100:tip");
  await app.press("id:arrow:100"); // open it
  await app.waitUntil(() => app.shows("id:row:151"));
  expect(app.shows("id:below:100")).toBe(false);
  await app.press("id:arrow:100"); // close it again
  await app.waitUntil(() => app.shows("id:below:100"));
});

test("a closed parent counts issues in the unknown state too, with its own words", async () => {
  const { app } = await openList({ storage: { ...TREE, "issues.closed.all": JSON.stringify(["110"]) } });
  expect(app.accessibility("id:below:110")?.label).toBe("1 issue below is unknown");
});

test("the Blocked type is in the filter menu, with three choices that always show and a count for each", async () => {
  const { app, stand } = await openList({ storage: TREE });
  await app.keyboard.press("f");
  await app.waitFor("id:filter-types");
  expect(app.accessibility("label:Blocked")).not.toBeNull();
  await app.press("label:Blocked");
  await app.waitFor("id:filter-choices");
  expect(last(stand.choiceQueries).kind).toBe("blocked");
  for (const name of ["Blocked (Has an open blocker), 2 issues", "Blocking (Blocks unfinished work), 3 issues", "Unknown (Blocked state is not known), 1 issue"]) {
    expect(app.accessibility(`label:${name}`)).not.toBeNull();
  }
  expect(app.shows("id:filter-none")).toBe(false); // no "none" choice
});

test("choosing Blocked filters the list, shows a chip and saves the ID, by mouse", async () => {
  const { app, stand } = await openList({ storage: TREE });
  await app.press("id:filter-button");
  await app.press("label:Blocked");
  await app.press("label:Blocked (Has an open blocker), 2 issues");
  await app.waitUntil(() => last(stand.queries).filters.blocked.length === 1);
  expect(last(stand.queries).filters.blocked).toEqual([BLOCKED]);
  await app.waitFor("id:filter-chips");
  expect(app.texts()).toContain("Blocked: Blocked");
  expect(app.accessibility("label:Remove filter Blocked: Blocked")).not.toBeNull();
  expect(JSON.parse(app.storage()["issues.filters.all"]!).blocked).toEqual([BLOCKED]);
  expect(app.texts()).toContain("2 of 25 issues");
  // Matches keep their parents (dimmed), and the other issues are gone.
  expect(app.shows("id:row:160")).toBe(true);
  expect(app.shows("id:row:151")).toBe(true);
  expect(app.shows("id:row:100")).toBe(true);
  expect(app.shows("id:row:133")).toBe(false);
  await app.press("label:Remove filter Blocked: Blocked");
  await app.waitUntil(() => last(stand.queries).filters.blocked.length === 0);
});

test("the Blocked filter works by keyboard: f, the type, a choice, Escape", async () => {
  const { app, stand } = await openList({ storage: TREE });
  await app.keyboard.press("f");
  await app.press("label:Blocked");
  await app.waitFor("id:filter-choices");
  await app.press("label:Unknown (Blocked state is not known), 1 issue");
  await app.waitUntil(() => last(stand.queries).filters.blocked.includes("blocked:unknown"));
  // OR inside the type: a second choice adds issues.
  await app.press("label:Blocking (Blocks unfinished work), 3 issues");
  await app.waitUntil(() => last(stand.queries).filters.blocked.length === 2);
  expect(last(stand.queries).filters.blocked).toEqual(["blocked:unknown", "blocked:blocking"]);
  await app.keyboard.press("escape");
  await app.keyboard.press("escape");
  await app.keyboard.press("escape");
  await app.waitUntil(() => !app.shows("id:filter-types"));
  expect(app.shows("id:row:115")).toBe(true);
  expect(app.shows("id:row:144")).toBe(true);
});

test("saved Blocked choices: old filters without the list load, new ones apply, and bad ones are dropped", async () => {
  const old = await openList({ storage: { ...TREE, "issues.filters.all": '{"statuses":[],"assignees":[],"labels":["label:ui"],"versions":[]}' } });
  expect(last(old.stand.queries).filters.labels).toEqual(["label:ui"]);
  expect(last(old.stand.queries).filters.blocked).toEqual([]);
  const saved = await openList({ storage: { ...TREE, "issues.filters.all": JSON.stringify({ blocked: [BLOCKED] }) } });
  expect(last(saved.stand.queries).filters.blocked).toEqual([BLOCKED]);
  await saved.app.waitFor("id:filter-chips");
  expect(saved.app.texts()).toContain("Blocked: Blocked");
  const bad = await openList({ storage: { ...TREE, "issues.filters.all": '{"blocked":[7,null,"",{}]}' } });
  expect(last(bad.stand.queries).filters.blocked).toEqual([]);
  expect(bad.app.shows("id:filter-chips")).toBe(false);
  // A choice that Rust does not know is kept, listed as no longer available, and can be removed.
  const gone = await openList({ wait: "id:state:empty", storage: { ...TREE, "issues.filters.all": JSON.stringify({ blocked: ["blocked:gone"] }) } });
  await gone.app.waitFor("id:filter-chips");
  expect(gone.app.texts()).toContain("Blocked: Unknown choice (no longer available)");
});

test("the Blocked filter works in both layouts, which share it", async () => {
  const { app, stand } = await openList({ storage: { ...TREE, "issues.filters.all": JSON.stringify({ blocked: [BLOCKED] }) } });
  await app.keyboard.press("t");
  await app.waitUntil(() => last(stand.queries).layout === "status");
  expect(last(stand.queries).filters.blocked).toEqual([BLOCKED]);
  await app.waitFor("id:blocked:160");
  expect(app.shows("id:row:133")).toBe(false);
});

test("markers and the Blocked filter are drawn in the light and the dark theme", async () => {
  for (const colorScheme of ["light", "dark"] as const) {
    const { app } = await openList({ storage: { ...TREE, "issues.filters.all": JSON.stringify({ blocked: [BLOCKED] }) }, colorScheme });
    await app.waitFor("id:blocked:160");
    expect(app.layout("id:blocked:160")?.width ?? 0).toBeGreaterThan(0);
    await app.keyboard.press("f");
    await app.waitFor("id:filter-types");
    await app.keyboard.press("escape");
    app.dispose();
  }
});

test("a read with no blocker data shows no marker at all", async () => {
  const plain = SAMPLES.map(({ blockedBy: _blockedBy, ...rest }) => rest);
  const stand = createStandIn({ samples: plain });
  const { app } = await openList({ stand, storage: TREE });
  for (const kind of ["blocked", "unknown", "blocking", "below"]) expect(app.shows(`id:${kind}:160`)).toBe(false);
  const asked: ViewQuery = last(stand.queries);
  expect(asked.filters.blocked).toEqual([]);
});

// The groupings of the list (story 7.5) with a stand-in for Rust. The groups, their order and the row IDs are Rust's and have Rust
// tests (`ext/jira/tests/views_groups.rs`). These tests check what TSX does: the menu and the palette, the choice for each view, the
// selection of one of an issue's rows and what acts on its issue, and the new read when the day ends.

import { expect, test } from "nsh/test";

import { viaPalette } from "../boards/bridge-driver";
import { createStandInClient } from "./bridge-client";
import { listQuery, sampleRead } from "./sample-data";
import { openList, selected, type ListApp } from "./test-driver";

const STORAGE = { "issues.view": "all", "issues.layout.all": "tree" };
const grouping = (storage: Record<string, string> = {}) => openList({ width: 1600, height: 1600, stand: createStandInClient(), storage: { ...STORAGE, ...storage } });
const byLabel = sampleRead(listQuery("all", "status", { group: "label" })).rows;
const IDS = byLabel.map((row) => row.id);
/** An issue with two labels: it has a row in each of the two groups. */
const twice = byLabel.filter((row) => row.kind === "issue" && byLabel.filter((other) => other.issueId === row.issueId).length === 2);
const name = (app: ListApp, id: string) => app.accessibility(`id:${id}`)?.name ?? "";

test("the palette groups the list: it shows the grouped list, and each view remembers its layout and grouping", async () => {
  const { app, stand } = await grouping();
  await viaPalette(app, "Group by label");
  await app.waitFor("id:row:group:label:none");
  expect(app.storage()["issues.group.all"]).toBe("label");
  expect(app.storage()["issues.layout.all"]).toBe("status");
  expect(stand.queries[stand.queries.length - 1]).toMatchObject({ view: "all", layout: "status", group: "label" });
  expect(app.storage()["issues.group.mine"]).toBeUndefined();
  await app.press("id:sidebar:mine");
  await app.waitUntil(() => stand.queries[stand.queries.length - 1]!.view === "mine");
  expect(stand.queries[stand.queries.length - 1]).toMatchObject({ group: "status" });
});

test("a saved grouping applies after a restart, and a bad one is ignored", async () => {
  const kept = await grouping({ "issues.layout.all": "status", "issues.group.all": "label" });
  await kept.app.waitFor("id:row:group:label:none");
  const bad = await grouping({ "issues.layout.all": "status", "issues.group.all": "colour" });
  expect(bad.stand.queries[bad.stand.queries.length - 1]).toMatchObject({ group: "status" });
});

test("the sort menu offers the groupings in the grouped list only, ticks the one in use, and a choice closes it", async () => {
  const { app } = await grouping();
  await app.press("id:sort-button");
  await app.waitFor("id:sort-menu");
  expect(app.shows("label:Group by label")).toBe(false);
  expect(app.shows("label:Sort by due date")).toBe(true);
  await app.keyboard.press("escape");
  await app.waitUntil(() => !app.shows("id:sort-menu"));
  await app.keyboard.press("t");
  await app.waitUntil(() => name(app, "sort-button").includes("Grouped by status"));
  await app.press("id:sort-button");
  await app.waitFor("label:Group by label");
  expect(app.accessibility("label:Group by status")?.checked).toBe("true");
  expect(app.accessibility("label:Group by label")?.checked).not.toBe("true");
  await app.press("label:Group by label");
  await app.waitFor("id:row:group:label:none");
  await app.waitUntil(() => !app.shows("id:sort-menu"));
  expect(name(app, "sort-button")).toContain("Grouped by label");
});

test("each row of an issue is selected by itself, acts on its issue, and gives way to the issue's row when the layout changes", async () => {
  expect(twice.length).toBeGreaterThan(1);
  const [first, second] = [twice[0]!, twice.filter((row) => row.issueId === twice[0]!.issueId)[1]!];
  const { app, copied } = await grouping({ "issues.layout.all": "status", "issues.group.all": "label" });
  await app.waitFor(`id:row:${second.id}`);
  await app.press(`id:row:${second.id}`);
  expect(selected(app, IDS)).toBe(second.id);
  expect(app.accessibility(`id:row:${first.id}`)?.selected).not.toBe(true);
  await app.waitUntil(() => app.texts().filter((text) => text === second.key).length > 2); // two rows and the details pane
  await app.keyboard.press("mod+shift+c");
  await app.waitUntil(() => copied.length === 1);
  expect(copied).toEqual([second.key]);
  await app.keyboard.press("t"); // the tree: the issue's row there
  await app.waitUntil(() => app.accessibility(`id:row:${second.issueId}`)?.selected === true);
});

test("grouped by due date, the list reads again when the day ends", async () => {
  // Rust says when the day ends. The first answers say "soon", and nothing else asks for a read.
  const soon = { ...sampleRead(listQuery("all", "tree")), dayEndsInMs: 300 };
  const stand = createStandInClient({ scripts: { read: { kind: "answer", value: soon } } });
  const { app } = await openList({ stand, storage: STORAGE });
  await app.waitUntil(() => stand.queries.length >= 3);
});

test("every choice of the sort menu shows at once, also in the smallest window", async () => {
  const { app } = await openList({ width: 1000, height: 640, stand: createStandInClient(), storage: { ...STORAGE, "issues.layout.all": "status" } });
  await app.press("id:sort-button");
  await app.waitFor("label:Group by status");
  for (const choice of ["Sort by updated", "Reverse the sort order", "Group by status", "Group by label"]) {
    const row = app.layout(`label:${choice}`)!;
    expect({ choice, clipped: row.clipped, inside: row.y + row.height <= 640 }).toEqual({ choice, clipped: false, inside: true });
  }
});

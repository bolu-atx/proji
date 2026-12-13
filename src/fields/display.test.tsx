// The "Display" menu (story 7.4) in Issues, Planning and Sprint, with a stand-in for Rust. The words of the values are Rust's and
// have Rust tests (`views/text.rs`, `agile/fields.rs`). These tests check what TSX does: the menu by key, mouse and palette, the
// choices that are kept for each view and board, what a narrow window hides, the names for screen readers and the card heights.

import { expect, test } from "nsh/test";

import { openPlanning, openSprint, viaPalette } from "../boards/bridge-driver";
import { CARD_GAP, cardHeight } from "../boards/sizes";
import { sampleWorld } from "../boards/stand-in";
import { createStandInClient } from "../issues/bridge-client";
import { listQuery, sampleRead } from "../issues/sample-data";
import { openList, selected, type ListApp } from "../issues/test-driver";
import { openStart, StartClient } from "../start/start-bridge-client";
import { DEFAULT_SHOWN } from "./fields";

const WIDE = { width: 1800, height: 900 };
const ALL = { assignee: true, due: true, labels: true, pulls: true };
const openIssues = (options: { width?: number; height?: number; storage?: Record<string, string> } = {}) =>
  openList({ ...WIDE, ...options, stand: createStandInClient(), storage: { "issues.view": "all", "issues.layout.all": "tree", ...options.storage } });
const saved = (app: ListApp, key: string) => JSON.parse(app.storage()[key]!) as unknown;
/** The issue rows of "All issues", top to bottom. The first few are on screen. */
const IDS = sampleRead(listQuery("all", "tree")).rows.map((row) => row.id);
const FIRST = IDS[0]!;
const nameOf = (app: ListApp, selector: string) => app.accessibility(selector)?.name ?? "";
const checked = (app: ListApp, field: string) => app.accessibility(`label:${field}`)?.checked === "true";

async function choose(app: ListApp, field: string) {
  await app.press(`label:${field}`);
}

test("d opens the menu, the choices show and hide the columns, the menu stays open and the focus goes back to the list", async () => {
  const { app } = await openIssues();
  expect(app.shows(`id:assignee:${FIRST}`)).toBe(false);
  await app.keyboard.press("d");
  await app.waitFor("id:display-menu");
  expect(checked(app, "Labels")).toBe(true);
  expect(checked(app, "Assignee")).toBe(false);
  await choose(app, "Assignee");
  await app.waitUntil(() => checked(app, "Assignee"));
  await choose(app, "Due date");
  await app.waitUntil(() => checked(app, "Due date"));
  expect(app.shows("id:display-menu")).toBe(true);
  expect(saved(app, "issues.fields.all")).toEqual(ALL);
  await app.keyboard.press("escape");
  await app.waitUntil(() => !app.shows("id:display-menu"));
  expect(app.shows(`id:assignee:${FIRST}`)).toBe(true);
  expect(app.shows(`id:due:${FIRST}`)).toBe(true);
  const before = selected(app, IDS);
  await app.keyboard.press("j"); // the list has the keys again
  await app.waitUntil(() => selected(app, IDS) !== before);
});

test("the keyboard chooses in the menu: Return checks the first field", async () => {
  const { app } = await openIssues();
  await app.keyboard.press("d");
  await app.waitFor("id:display-menu");
  await app.keyboard.press("enter");
  await app.waitUntil(() => checked(app, "Assignee"));
  await app.keyboard.press("down");
  await app.keyboard.press("down");
  await app.keyboard.press("enter"); // the labels
  await app.waitUntil(() => !checked(app, "Labels"));
  expect(saved(app, "issues.fields.all")).toEqual({ assignee: true, due: false, labels: false, pulls: true });
});

test("the palette runs the same actions, and each view of Issues keeps its own choice", async () => {
  const { app } = await openIssues({ storage: { "issues.fields.mine": JSON.stringify({ assignee: false, due: true, labels: false }) } });
  await viaPalette(app, "Show or hide the assignee");
  await app.waitUntil(() => app.storage()["issues.fields.all"] !== undefined);
  expect(saved(app, "issues.fields.all")).toEqual({ ...DEFAULT_SHOWN.issues, assignee: true });
  await app.waitFor(`id:assignee:${FIRST}`);
  await app.press("id:sidebar:mine");
  const mine = sampleRead(listQuery("mine", "tree")).rows[0]!.id;
  await app.waitFor(`id:due:${mine}`);
  expect(app.shows(`id:assignee:${mine}`)).toBe(false);
});

test("a saved choice applies after a restart, and the name of a row says the chosen fields", async () => {
  const { app } = await openIssues({ storage: { "issues.fields.all": JSON.stringify(ALL) } });
  await app.waitFor(`id:assignee:${FIRST}`);
  const name = nameOf(app, `id:row:${FIRST}`);
  expect(name.includes("Assignee:") || name.includes("Unassigned.")).toBe(true);
  expect(name.includes("Due ") || name.includes("No due date.")).toBe(true);
});

test("a narrow window hides the added columns, and screen readers still get the values", async () => {
  const { app } = await openIssues({ width: 1000, height: 640, storage: { "issues.fields.all": JSON.stringify(ALL) } });
  expect(app.shows(`id:due:${FIRST}`)).toBe(false);
  expect(app.shows(`id:assignee:${FIRST}`)).toBe(false);
  const name = nameOf(app, `id:row:${FIRST}`);
  expect(name.includes("Due ") || name.includes("No due date.")).toBe(true);
});

test("Planning adds the three columns for its board only, and says them in the row's name", async () => {
  const world = sampleWorld();
  world.issues["1"]!.due = "Dec 4";
  const { app } = await openPlanning({ ...WIDE, stand: createStandInClient({ boards: { world } }) });
  expect(app.shows("id:assignee:sprint:1/1")).toBe(false);
  await app.keyboard.press("d");
  await app.waitFor("id:display-menu");
  for (const field of ["Assignee", "Due date", "Labels"]) await choose(app, field);
  await app.keyboard.press("escape");
  await app.waitFor("id:assignee:sprint:1/1");
  expect(nameOf(app, "id:assignee:sprint:1/1")).toBe("Ada Lovelace");
  expect(nameOf(app, "id:due:sprint:1/1")).toBe("Due Dec 4");
  expect(nameOf(app, "id:labels:sprint:1/1")).toBe("sync");
  expect(nameOf(app, "id:row:sprint:1/1")).toContain("Assignee: Ada Lovelace. Due Dec 4. Labels: sync.");
  expect(saved(app, "planning.fields.7")).toEqual(ALL);
  expect(app.storage()["sprint.fields.7"]).toBeUndefined();
  await app.keyboard.press("mod+3");
  await app.waitFor("id:card:1");
  expect(app.shows("id:due:1")).toBe(false); // Sprint has its own choice
});

test("a Sprint card can show the due date and labels and hide the assignee, and all cards keep one height", async () => {
  const world = sampleWorld();
  world.issues["1"]!.due = "Dec 4";
  const { app } = await openSprint({ ...WIDE, stand: createStandInClient({ boards: { world } }) });
  expect(app.texts()).toContain("Ada Lovelace");
  expect(app.layout("id:card:1")!.height).toBe(cardHeight(DEFAULT_SHOWN.sprint) - CARD_GAP);
  await app.press("id:display-button");
  await app.waitFor("id:display-menu");
  for (const field of ["Due date", "Labels", "Assignee"]) await choose(app, field);
  await app.keyboard.press("escape");
  await app.waitFor("id:due:1");
  expect(nameOf(app, "id:due:1")).toBe("Due Dec 4");
  expect(nameOf(app, "id:labels:1")).toBe("sync");
  expect(app.texts()).not.toContain("Ada Lovelace");
  const height = cardHeight({ assignee: false, due: true, labels: true, pulls: true }) - CARD_GAP;
  for (const id of ["1", "2", "3"]) expect(app.layout(`id:card:${id}`)!.height).toBe(height); // also a card with no due date
  expect(nameOf(app, "id:card:1")).toContain("Due Dec 4. Labels: sync.");
  expect(saved(app, "sprint.fields.7")).toEqual({ assignee: false, due: true, labels: true, pulls: true });
});

/** A board with many cards in the first lane. */
function tallWorld() {
  const world = sampleWorld();
  const ids = Array.from({ length: 30 }, (_, at) => String(100 + at));
  for (const id of ids) world.issues[id] = { ...world.issues["6"]!, id, key: `APP-${id}`, title: `Card ${id}` };
  world.sprints[0]!.issues = ids;
  return world;
}

test("scrolling to a card works with taller cards, also for the card that was selected when they grew", async () => {
  const { app } = await openSprint({ width: 1600, height: 700, stand: createStandInClient({ boards: { world: tallWorld() } }) });
  const inView = (id: string) => {
    const list = app.layout("id:list:0");
    const card = app.layout(`id:card:${id}`);
    return list !== null && card !== null && card.y >= list.y - 1 && card.y + card.height <= list.y + list.height + 1;
  };
  for (let step = 0; step < 12; step++) await app.keyboard.press("j");
  await app.waitUntil(() => inView("112"));
  await viaPalette(app, "Show or hide the due date");
  await viaPalette(app, "Show or hide the labels");
  await app.waitUntil(() => inView("112"));
  for (let step = 0; step < 12; step++) await app.keyboard.press("j");
  await app.waitUntil(() => inView("124"));
  expect(app.layout("id:card:124")!.height).toBe(cardHeight(ALL) - CARD_GAP);
});

test("in the smallest window every button of the Issues header and every row's date stay inside the pane", async () => {
  const { app } = await openIssues({ width: 1000, height: 640, storage: { "issues.fields.all": JSON.stringify(ALL) } });
  const pane = app.layout("id:pane:main")!;
  const right = pane.x + pane.width;
  for (const id of ["close-all", "open-all", "display-button", "sort-button", "filter-button", "layout:tree", "layout:status"]) {
    const button = app.layout(`id:${id}`)!;
    expect(button.width).toBeGreaterThan(20);
    expect(button.x + button.width).toBeLessThanOrEqual(right);
  }
  expect(app.layout("id:view-title")!.width).toBeGreaterThan(40);
  const list = app.layout("id:list")!;
  expect(list.x + list.width).toBeLessThanOrEqual(right);
  const row = app.layout(`id:row:${FIRST}`)!;
  expect(row.x + row.width).toBeLessThanOrEqual(right);
  const date = app.layout(`id:date:${FIRST}`)!; // the last part of the row
  expect(date.x + date.width).toBeLessThanOrEqual(right);
});

test("in Planning a chosen column takes the room of the epic when there is not room for both", async () => {
  const epics = (app: ListApp) => app.texts().filter((text) => text === "Faster sync").length; // also in the sidebar
  const before = await openPlanning({ width: 1280, height: 800 });
  const after = await openPlanning({ width: 1280, height: 800, storage: { "planning.fields.7": JSON.stringify(ALL) } });
  await after.app.waitFor("id:labels:sprint:1/1");
  expect(epics(after.app)).toBe(1);
  expect(epics(before.app)).toBeGreaterThan(1);
});

test("added columns leave the titles their room, and beside them long labels keep to one column", async () => {
  // A blocker marker, a warning and a deep indent also take room, as they did before the columns: those rows are not measured here.
  const plain = sampleRead(listQuery("all", "tree")).rows.filter((row) => !row.warning && !row.blocked && !row.blocking && !row.blockedUnknown && row.level <= 3);
  expect(plain.some((row) => row.id === "170")).toBe(true); // two long labels
  for (const width of [1280, 1360, 1440, 1480, 1560, 1800]) {
    const { app } = await openIssues({ width, height: 1600, storage: { "issues.fields.all": JSON.stringify(ALL) } });
    const narrow = plain.filter((row) => (app.layout(`id:title:${row.id}`)?.width ?? Infinity) < 80).map((row) => row.id);
    expect({ window: width, narrow }).toEqual({ window: width, narrow: [] });
    if (app.shows("id:assignee:170")) expect(app.layout("id:label-column:170")!.width).toBeLessThanOrEqual(112);
  }
});

test("a choice cannot be made before the saved choices were read, so that none is replaced", async () => {
  const kept = JSON.stringify({ assignee: false, due: true, labels: false });
  // `holdOpen`: the saved issues are still opening, and the saved choices are not applied yet.
  const client = new StartClient({ stands: [{ holdOpen: true }] });
  const app = await openStart(client, { wait: "id:state:loading", storage: { "issues.fields.mine": kept } });
  expect(app.enabled("id:display-button")).toBe(false);
  await app.keyboard.press("d");
  await app.wait(300);
  expect(app.shows("id:display-menu")).toBe(false);
  expect(app.storage()["issues.fields.mine"]).toBe(kept);
  await client.settle("open");
  await app.waitUntil(() => app.enabled("id:display-button"));
});

test("in a window of the usual size each added column shows beside the labels", async () => {
  for (const field of ["assignee", "due"] as const) {
    const { app } = await openIssues({ width: 1280, height: 800, storage: { "issues.fields.all": JSON.stringify({ ...DEFAULT_SHOWN.issues, [field]: true }) } });
    await app.waitFor(`id:row:${FIRST}`);
    expect({ field, shows: app.shows(`id:${field}:${FIRST}`) }).toEqual({ field, shows: true });
  }
});

test("with an added column every row keeps some title, also one with markers and a parent's key: the labels give way", async () => {
  for (const layout of ["tree", "status"] as const) {
    const { app } = await openIssues({ width: 1280, height: 1600, storage: { "issues.layout.all": layout, "issues.fields.all": JSON.stringify({ assignee: true, due: false, labels: true }) } });
    const rows = sampleRead(listQuery("all", layout)).rows.filter((row) => row.kind === "issue");
    if (layout === "tree") expect(rows.some((row) => row.warning)).toBe(true); // also a row with a warning, which has the least room
    await app.waitFor(`id:assignee:${rows[0]!.id}`);
    const list = app.layout("id:list")!;
    const bad = rows.flatMap((row) => {
      const title = app.layout(`id:title:${row.id}`);
      const date = app.layout(`id:date:${row.id}`);
      const good = title !== null && date !== null && title.width >= 80 && date.x + date.width <= list.x + list.width;
      return good ? [] : [{ id: row.id, title: title?.width ?? null }];
    });
    expect({ layout, bad }).toEqual({ layout, bad: [] });
  }
});

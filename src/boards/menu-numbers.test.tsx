// Number keys in the two "m" menus (story 7.10), with the stand-in. A number does exactly what choosing its row does, and only in the
// list that is on screen. The headless keyboard cannot hold a key down: the tests check that the bindings never ask for repeats.

import { expect, test } from "nsh/test";

import { planBindings } from "../shortcuts/plan";
import { menuNumberActions, NUMBER_ACTIONS, numberKey, takeNumbers } from "../ui/menu-numbers";
import { createStandIn, openPlanning, openSprint, type StandInClient } from "./bridge-driver";
import { sampleWorld } from "./stand-in";

const sent = (stand: StandInClient, name: string) => stand.changes.calls.filter((call) => call.name === name);
const changes = () => ({ columnMoves: { kind: "build", name: "columnChanges" } }) as const;

test("1 to 9 are the first nine rows, 0 is the tenth, and only a list on screen can be chosen from", () => {
  expect([0, 8, 9, 10].map(numberKey)).toEqual(["1", "9", "0", undefined]);
  const actions = menuNumberActions();
  const chosen: string[] = [];
  const press = (key: string) => {
    const action = actions.find((one) => one.keys[0] === key)!;
    if (action.enabled!()) action.run();
  };
  press("1");
  const rows = Array.from({ length: 11 }, (_, n) => ({ id: `row${n + 1}`, disabled: n === 1 }));
  const first = takeNumbers({ rows: () => rows, choose: (id) => chosen.push(id) });
  for (const key of ["1", "2", "9", "0"]) press(key);
  expect(chosen).toEqual(["row1", "row9", "row10"]); // row 2 cannot be chosen
  const second = takeNumbers({ rows: () => [{ id: "other" }], choose: (id) => chosen.push(id) });
  first(); // the first list goes after the second one came: the second one keeps the keys
  press("1");
  press("2"); // it has one row
  second();
  press("1");
  expect(chosen).toEqual(["row1", "row9", "row10", "other"]);
});

test("the keys are bound only in a layer that allows them, and never repeat while they are held", () => {
  const actions = menuNumberActions();
  expect(planBindings(actions, "planning", null)).toEqual([]);
  expect(planBindings(actions, "planning", { id: "board-menu", allow: [] })).toEqual([]);
  const bound = planBindings(actions, "planning", { id: "board-menu", allow: NUMBER_ACTIONS });
  expect(bound.map((one) => one.keystroke).sort()).toEqual(["0", "1", "2", "3", "4", "5", "6", "7", "8", "9"]);
  for (const one of bound) expect(one.options.repeat).toBe(false);
});

test("Planning: the rows show their numbers, and a number moves to its place once, as Return does", async () => {
  const request = async (choose: (app: Awaited<ReturnType<typeof openPlanning>>["app"]) => Promise<void>) => {
    const { app, stand } = await openPlanning({ clock: true, stand: createStandIn() });
    await app.keyboard.press("j");
    await app.keyboard.press("5"); // no menu yet
    await app.keyboard.press("m");
    await app.waitFor("id:move-menu");
    for (const number of ["1", "5", "6"]) expect(app.texts()).toContain(number);
    expect(sent(stand, "moveIssues").length).toBe(0);
    await choose(app);
    await app.waitUntil(() => sent(stand, "moveIssues").length > 0);
    await app.wait(300);
    expect(sent(stand, "moveIssues").length).toBe(1);
    expect(app.shows("id:move-menu")).toBe(false);
    return sent(stand, "moveIssues")[0];
  };
  const byReturn = await request(async (app) => {
    await app.keyboard.press("enter"); // the first row is the first place
  });
  const byNumber = await request(async (app) => {
    await app.keyboard.press("1");
    await app.keyboard.press("1"); // the menu is gone
  });
  expect(byNumber).toEqual(byReturn);
});

test("Planning: the places come first (sprints, then the backlog), then the four orders", async () => {
  const { app } = await openPlanning({ clock: true, stand: createStandIn() });
  await app.keyboard.press("j");
  await app.keyboard.press("m");
  await app.waitFor("id:move-menu");
  const texts = app.texts();
  const at = (text: string) => texts.lastIndexOf(text);
  const backlog = at("Backlog");
  expect(backlog).toBeGreaterThan(-1);
  const orders = ["Move the rows up", "Move the rows down", "Move the rows to the top", "Move the rows to the bottom"].map(at);
  expect(orders[0]).toBeGreaterThan(backlog);
  expect(orders).toEqual([...orders].sort((a, b) => a - b));
});

test("Planning on a real site: the move menu names the site and project, and chooses nothing in its first half second", async () => {
  const note = "Changes go to https://proji-test.invalid, project APP.";
  const { app, stand } = await openPlanning({ clock: true, stand: createStandIn({ changes: { available: { available: true, text: null, note, badge: "Real changes: APP" } } }) });
  await app.keyboard.press("j");
  await app.keyboard.press("m");
  await app.waitFor("id:move-menu");
  expect(app.accessibility("id:move-menu-real")?.name).toBe(note);
  await app.keyboard.press("enter");
  await app.keyboard.press("1");
  await app.wait(800);
  expect(sent(stand, "moveIssues")).toEqual([]);
  expect(app.shows("id:move-menu")).toBe(true);
  await app.keyboard.press("enter");
  await app.waitUntil(() => sent(stand, "moveIssues").length === 1);
});

test("Planning: when the site note changes while the move menu is open, the half second starts again", async () => {
  const at = (key: string) => ({ available: true, text: null, note: `Changes go to https://proji-test.invalid, project ${key}.`, badge: `Real changes: ${key}` });
  for (const before of [{ available: true, text: null }, at("APP")]) {
    const { app, stand } = await openPlanning({ clock: true, stand: createStandIn({ changes: { available: before } }) });
    await app.keyboard.press("j");
    await app.keyboard.press("m");
    await app.waitFor("id:move-menu");
    await app.wait(800); // the first wait is over
    await stand.fireChanges(at("OPS"));
    await app.waitUntil(() => app.accessibility("id:move-menu-real")?.name === at("OPS").note);
    await app.keyboard.press("enter"); // nobody has read the new note yet
    await app.wait(800);
    expect(sent(stand, "moveIssues")).toEqual([]);
    expect(app.shows("id:move-menu")).toBe(true);
    await app.keyboard.press("enter");
    await app.waitUntil(() => sent(stand, "moveIssues").length === 1);
    app.dispose();
  }
});

test("Planning: an event with the same site note does not start the half second again", async () => {
  const here = { available: true, text: null, note: "Changes go to https://proji-test.invalid, project APP.", badge: "Real changes: APP" };
  const { app, stand } = await openPlanning({ clock: true, stand: createStandIn({ changes: { available: here } }) });
  await app.keyboard.press("j");
  await app.keyboard.press("m");
  await app.waitFor("id:move-menu");
  await app.wait(800);
  await stand.fireChanges({ ...here });
  await app.keyboard.press("enter");
  await app.wait(300); // less than the half second
  expect(sent(stand, "moveIssues").length).toBe(1);
});

test("Planning by person: a row that cannot be chosen shows its number, and its key does nothing", async () => {
  const { app, stand } = await openPlanning({ clock: true, stand: createStandIn(), storage: { "planning.person.7": "on" } });
  await app.keyboard.press("j");
  await app.keyboard.press("m");
  await app.waitFor("id:move-menu");
  const rows = ["Move the rows up", "Move the rows down", "Move the rows to the top", "Move the rows to the bottom"];
  for (const label of rows) expect(app.accessibility(`label:${label}`)?.disabled).toBe(true);
  expect(app.texts()).toContain("3");
  for (const key of ["3", "4", "5", "6", "9"]) await app.keyboard.press(key); // there is no ninth row
  await app.wait(200);
  expect(app.shows("id:move-menu")).toBe(true);
  expect(sent(stand, "moveIssues").length).toBe(0);
  await app.keyboard.press("1");
  await app.waitUntil(() => sent(stand, "moveIssues").length === 1);
});

test("Sprint: a number chooses the column, then another press chooses the change, once", async () => {
  const { app, stand } = await openSprint({ clock: true, stand: createStandIn({ scripts: { ...changes(), changeStatus: { kind: "hold" } } }) });
  await app.keyboard.press("m");
  await app.waitFor("id:column-columns");
  await app.keyboard.press("1");
  await app.waitFor("id:column-list");
  await app.wait(800);
  expect(sent(stand, "columnMoves")).toEqual([{ name: "columnMoves", issueId: "1", statusIds: ["c2"] }]);
  expect(sent(stand, "changeStatus")).toEqual([]); // the first press chose only the column
  await app.keyboard.press("2");
  await app.keyboard.press("2");
  await app.keyboard.press("1");
  await app.wait(300);
  expect(sent(stand, "changeStatus")).toEqual([{ name: "changeStatus", issueId: "1", list: 7, changeId: "31" }]);
  await stand.release("changeStatus", { kind: "done", issueId: "1", title: "Done", whatToDo: "The change was made.", screenName: "Done", unavailable: false });
});

test("Sprint: presses while the second list loads choose nothing, also after it is there", async () => {
  const { app, stand } = await openSprint({ clock: true, stand: createStandIn({ scripts: { columnMoves: { kind: "hold" } } }) });
  await app.keyboard.press("m");
  await app.waitFor("id:column-columns");
  for (let i = 0; i < 4; i++) await app.keyboard.press("1");
  await app.waitFor("id:column-loading");
  expect(sent(stand, "columnMoves").length).toBe(1);
  const row = { id: "21", name: "Start progress", toId: "2", toName: "Doing", toCategory: "indeterminate", canChoose: true, openInJira: false, reason: null };
  await stand.release("columnMoves", { issueId: "1", list: 7, currentStatusId: "1", text: null, changes: [row] });
  await app.waitFor("id:column-list");
  await app.wait(800);
  expect(sent(stand, "changeStatus")).toEqual([]);
  await app.keyboard.press("1");
  await app.waitUntil(() => sent(stand, "changeStatus").length === 1);
});

test("Sprint: a second tap right after the second list came chooses nothing, and a later press does", async () => {
  const { app, stand } = await openSprint({ clock: true, stand: createStandIn({ scripts: changes() }) });
  await app.keyboard.press("m");
  await app.waitFor("id:column-columns");
  await app.keyboard.press("1");
  await app.waitFor("id:column-list");
  await app.keyboard.press("1"); // a double tap: nobody has read this list yet
  await app.wait(800);
  expect(sent(stand, "changeStatus")).toEqual([]);
  expect(app.shows("id:column-list")).toBe(true);
  await app.keyboard.press("1");
  await app.waitUntil(() => sent(stand, "changeStatus").length === 1);
});

test("Sprint: a second Return or press right after the second list came chooses nothing, and a later one does", async () => {
  for (const choose of ["return", "press"] as const) {
    const { app, stand } = await openSprint({ clock: true, stand: createStandIn({ scripts: changes() }) });
    const act = () => (choose === "return" ? app.keyboard.press("enter") : app.press("label:Start progress"));
    await app.keyboard.press("m");
    await app.waitFor("id:column-columns");
    await app.keyboard.press("enter");
    await app.waitFor("id:column-list");
    await act(); // nobody has read this list yet
    await app.wait(800);
    expect(sent(stand, "changeStatus")).toEqual([]);
    expect(app.shows("id:column-list")).toBe(true);
    await act();
    await app.waitUntil(() => sent(stand, "changeStatus").length === 1);
    app.dispose();
  }
});

test("numbers do nothing in the board menu, and the hint bar does not list them", async () => {
  const world = sampleWorld();
  const { app } = await openSprint({ clock: true, stand: createStandIn({ boards: { world } }) });
  await app.keyboard.press("b");
  await app.waitFor("id:board-menu");
  await app.keyboard.press("2");
  await app.wait(200);
  expect(app.shows("id:board-menu")).toBe(true);
  await app.keyboard.press("escape");
  await app.waitUntil(() => !app.shows("id:board-menu"));
  await app.keyboard.press("m");
  await app.waitFor("id:column-columns");
  expect(app.texts().some((text) => text.startsWith("Choose row"))).toBe(false);
});

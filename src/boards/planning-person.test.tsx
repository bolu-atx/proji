// Planning grouped by person (story 7.6), with the stand-in. The order of the people, the counts and every rule are Rust's
// (`agile_view/people.rs`, with Rust tests). These tests check the choice, the headings, the keys and what is off while grouped.

import { expect, test } from "nsh/test";

import { createStandIn, openPlanning, selectedItem, viaPalette } from "./bridge-driver";
import { RANK_OFF } from "./stand-in";

const ON = { "planning.person.7": "on" };
const ADA = "person:sprint:1:Ada Lovelace";

test("the Display menu groups by person, marks the choice, keeps it for the board and turns it off again", async () => {
  const { app } = await openPlanning();
  expect(app.shows(`id:row:${ADA}`)).toBe(false);
  await app.keyboard.press("j"); // sprint:1/1
  await app.keyboard.press("d");
  await app.waitFor("id:display-menu");
  await app.press("label:Group by person");
  await app.waitFor(`id:row:${ADA}`);
  expect(app.shows("id:display-menu")).toBe(true); // it stays open, like the fields
  await app.waitUntil(() => app.storage()["planning.person.7"] === "on");
  expect(selectedItem(app)).toBe("sprint:1/1"); // the selected issue stays
  await app.press("label:Group by person");
  await app.waitUntil(() => !app.shows(`id:row:${ADA}`));
  await app.waitUntil(() => app.storage()["planning.person.7"] === "off");
});

test("the palette runs the same action, and a saved choice of one board applies to that board only", async () => {
  const other = await openPlanning({ storage: { "planning.person.8": "on" } });
  expect(other.app.shows(`id:row:${ADA}`)).toBe(false);
  await viaPalette(other.app, "Turn Group by person on or off");
  await other.app.waitFor(`id:row:${ADA}`);
  other.app.dispose();
  const bad = await openPlanning({ storage: { "planning.person.7": "yes" } });
  expect(bad.app.shows(`id:row:${ADA}`)).toBe(false);
  bad.app.dispose();
  const saved = await openPlanning({ storage: ON });
  await saved.app.waitFor(`id:row:${ADA}`);
});

test("a heading has its name and count, and neither the keys nor a press select it", async () => {
  const { app } = await openPlanning({ storage: ON });
  await app.waitFor(`id:row:${ADA}`);
  const heading = app.accessibility(`id:row:${ADA}`);
  expect(heading?.name).toContain("Ada Lovelace, ");
  // The list is a tree: the section, the person, the issue.
  expect(heading?.role).toBe("treeitem");
  expect(["sprint:1", ADA, "sprint:1/1"].map((id) => app.accessibility(`id:row:${id}`)?.level)).toEqual([1, 2, 3]);
  expect(selectedItem(app)).toBe("sprint:1");
  await app.keyboard.press("j"); // over Ada's heading
  expect(selectedItem(app)).toBe("sprint:1/1");
  let pressed = true;
  await app.press(`id:row:${ADA}`).catch((error: unknown) => {
    pressed = !String(error).includes("no pressable view");
  });
  expect(pressed).toBe(false); // nothing to press
  expect(selectedItem(app)).toBe("sprint:1/1");
  await app.keyboard.press("k");
  expect(selectedItem(app)).toBe("sprint:1");
});

test("while grouped no key reorders, and the move menu says why and still moves to another place", async () => {
  const stand = createStandIn();
  const { app } = await openPlanning({ stand, storage: ON });
  await app.waitFor(`id:row:${ADA}`);
  await app.keyboard.press("j");
  for (const key of ["shift+up", "shift+down", "shift+home", "shift+end"]) await app.keyboard.press(key);
  await app.keyboard.press("m");
  await app.waitFor("id:move-menu");
  expect(app.texts()).toContain(RANK_OFF);
  for (const label of ["Move the rows up", "Move the rows down", "Move the rows to the top", "Move the rows to the bottom"]) {
    expect(app.accessibility(`label:${label}`)?.disabled).toBe(true);
  }
  expect(stand.changes.calls.some((call) => call.name === "moveIssues")).toBe(false);
  await app.press("label:Backlog");
  await app.waitUntil(() => stand.changes.calls.some((call) => call.name === "moveIssues"));
  const sent = stand.changes.calls.filter((call) => call.name === "moveIssues");
  expect(sent).toEqual([{ name: "moveIssues", issues: ["1"], toPlace: "backlog" }]);
});

test("not grouped, the move menu has no reason and its moves are on", async () => {
  const { app } = await openPlanning();
  await app.keyboard.press("j");
  await app.keyboard.press("m");
  await app.waitFor("id:move-menu");
  expect(app.texts()).not.toContain(RANK_OFF);
  expect(app.accessibility("id:row:sprint:1/1")?.level).toBe(2); // right under its section
  expect(app.accessibility("label:Move the rows down")?.disabled).not.toBe(true);
});

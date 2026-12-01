// Planning with completed work hidden (story 7.8), with the stand-in. What is completed, the counts and every sentence are Rust's
// (`agile/hide.rs`, with Rust tests). These tests check the two choices, what is saved, and what the screen does with hidden rows.

import { expect, test } from "nsh/test";

import { createStandIn, openPlanning, openSprint, selectedItem, viaPalette } from "./bridge-driver";
import { hideText, parseHide } from "./choices";
import { sampleWorld } from "./stand-in";

const DONE = "id:row:sprint:1/3";
const HIDDEN = { "planning.hide.7": "issues" };
const doneEpic = () => createStandIn({ boards: { world: { ...sampleWorld(), doneEpic: true } } });

test("only a known saved choice hides something", () => {
  for (const text of ["issues", "epics", "issues,epics"]) expect(hideText(parseHide(text))).toBe(text);
  for (const bad of ["", "on", "epics,issues", "issues,", null, 1, {}]) expect(parseHide(bad)).toEqual({ issues: false, epics: false });
});

test("the Display menu hides completed issues, says how many, keeps the choice for the board and shows them again", async () => {
  const { app } = await openPlanning();
  expect(app.shows(DONE)).toBe(true);
  const before = app.accessibility("id:row:sprint:1")?.name ?? "";
  expect(before).toContain("4 issues");
  await app.keyboard.press("d");
  await app.waitFor("id:display-menu");
  await app.press("label:Hide completed issues");
  await app.waitUntil(() => !app.shows(DONE));
  expect(app.shows("id:display-menu")).toBe(true); // it stays open, like the fields
  // On its own line at the end of the section: in a narrow window the header has no room for it.
  expect(app.texts()).toContain("1 completed issue is hidden.");
  const note = app.layout("id:empty:hidden:sprint:1")!;
  expect(note.y).toBeGreaterThan(app.layout("id:row:sprint:1/4")!.y);
  expect(app.accessibility("id:row:sprint:1")?.name).toContain("1 completed hidden");
  await app.waitUntil(() => app.storage()["planning.hide.7"] === "issues");
  await app.press("label:Hide completed issues");
  await app.waitFor(DONE);
  await app.waitUntil(() => app.storage()["planning.hide.7"] === "");
  expect(app.accessibility("id:row:sprint:1")?.name).toBe(before);
});

test("the two choices are apart, the palette runs both, and a saved choice applies to its own board only", async () => {
  const other = await openPlanning({ storage: { "planning.hide.8": "issues,epics" }, stand: doneEpic() });
  expect(other.app.shows(DONE)).toBe(true);
  expect(other.app.shows("id:epic:epic:50")).toBe(true);
  await viaPalette(other.app, "Turn Hide completed epics on or off");
  await other.app.waitUntil(() => !other.app.shows("id:epic:epic:50"));
  expect(other.app.texts()).toContain("1 completed epic hidden");
  expect(other.app.shows(DONE)).toBe(true);
  await viaPalette(other.app, "Turn Hide completed issues on or off");
  await other.app.waitUntil(() => !other.app.shows(DONE));
  await other.app.waitUntil(() => other.app.storage()["planning.hide.7"] === "issues,epics");
  other.app.dispose();
  const bad = await openPlanning({ storage: { "planning.hide.7": "yes" } });
  expect(bad.app.shows(DONE)).toBe(true);
  bad.app.dispose();
  const saved = await openPlanning({ storage: HIDDEN });
  await saved.app.waitFor("id:row:sprint:1/2");
  expect(saved.app.shows(DONE)).toBe(false);
});

test("an epic that the filter names stays, so that the filter can be turned off", async () => {
  const { app } = await openPlanning({ storage: { "planning.hide.7": "epics" }, stand: doneEpic() });
  await app.waitUntil(() => app.texts().includes("1 completed epic hidden"));
  await viaPalette(app, "Turn Hide completed epics on or off");
  await app.waitFor("id:epic:epic:50");
  await app.press("id:epic:epic:50");
  await app.waitUntil(() => app.accessibility("id:epic:epic:50")?.selected === true);
  await viaPalette(app, "Turn Hide completed epics on or off");
  await app.waitUntil(() => app.storage()["planning.hide.7"] === "epics");
  await app.wait(100);
  expect(app.shows("id:epic:epic:50")).toBe(true);
  await app.press("id:epic:epic:50");
  await app.waitUntil(() => !app.shows("id:epic:epic:50"));
});

test("a hidden row leaves the move choice, and a nearby row is selected", async () => {
  const { app } = await openPlanning();
  for (let i = 0; i < 3; i++) await app.keyboard.press("j");
  expect(selectedItem(app)).toBe("sprint:1/3");
  await app.keyboard.press("x");
  await app.waitUntil(() => app.accessibility("id:select:sprint:1/3")?.selected === true);
  await viaPalette(app, "Turn Hide completed issues on or off");
  await app.waitUntil(() => !app.shows(DONE));
  expect(selectedItem(app)).toBe("sprint:1/4");
  await viaPalette(app, "Turn Hide completed issues on or off");
  await app.waitFor(DONE);
  expect(app.accessibility("id:select:sprint:1/3")?.selected).not.toBe(true);
});

test("a section with only completed issues says that they are hidden, and it works with Group by person", async () => {
  const world = sampleWorld();
  world.issues["5"] = { ...world.issues["5"]!, status: "Done", kind: "done", assignee: { id: "u9", name: "Cy Done" } };
  const { app } = await openPlanning({ storage: { ...HIDDEN, "planning.person.7": "on" }, stand: createStandIn({ boards: { world } }) });
  await app.waitUntil(() => app.texts().includes("Only completed issues are here, and they are hidden."));
  expect(app.shows("id:row:person:sprint:2:Cy Done")).toBe(false);
  expect(app.shows("id:row:person:sprint:1:Ada Lovelace")).toBe(true);
});

test("Sprint has neither choice and hides nothing", async () => {
  const { app } = await openSprint({ storage: { ...HIDDEN } });
  await app.waitFor("id:card:3");
  await app.keyboard.press("d");
  await app.waitFor("id:display-menu");
  expect(app.texts()).toContain("Group by person");
  expect(app.texts()).not.toContain("Hide completed issues");
});

test("an epic with older done work that is not counted says so on a line of its own, and its title keeps its room", async () => {
  const planningWith = (olderMissing: boolean) => openPlanning({ stand: createStandIn({ boards: { world: { ...sampleWorld(), olderMissing } } }) });
  const plain = await planningWith(false);
  expect(plain.app.shows("id:epic-note:epic:50")).toBe(false);
  const before = plain.app.layout("id:epic:epic:50")!;
  plain.app.dispose();
  const { app } = await planningWith(true);
  expect(app.texts()).toContain("Older done work not counted");
  expect(app.texts()).toContain("1/2"); // the number beside the title stays short
  const row = app.layout("id:epic:epic:50")!;
  const note = app.layout("id:epic-note:epic:50")!;
  expect([row.width, row.height]).toEqual([before.width, before.height]);
  expect(note.y).toBeGreaterThan(row.y + row.height);
  expect(app.layout("id:epic:epic:none")!.y).toBeGreaterThan(note.y + note.height - 1); // the next epic is below it
});

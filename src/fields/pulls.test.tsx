// The pull request markers (story 6.11) in Issues, Planning, Sprint and the map's card, with stand-ins for Rust. Rust
// parses the Development field and writes the color, the count and every word (ext/jira/src/pull_summary_tests.rs,
// pull_mark.rs, tests/sync_pull_summary.rs). These tests check what TSX owns: the marker shows with Rust's words as
// its tooltip and name, the row's name says it, and the "Display" choice hides it by menu and palette.

import { expect, test } from "nsh/test";

import { openPlanning, openSprint, viaPalette } from "../boards/bridge-driver";
import { createStandInClient } from "../issues/bridge-client";
import { openList, type ListApp } from "../issues/test-driver";

const WIDE = { width: 1800, height: 900 };
const openIssues = (storage: Record<string, string> = {}) =>
  openList({ ...WIDE, stand: createStandInClient(), storage: { "issues.view": "all", "issues.layout.all": "tree", ...storage } });
const saved = (app: ListApp, key: string) => JSON.parse(app.storage()[key]!) as Record<string, boolean>;

test("an Issues row shows the marker with the count above 1, Rust's words as its tooltip and in the row's name", async () => {
  const { app } = await openIssues();
  await app.waitFor("id:pulls:142");
  const tip = "2 pull requests, merged";
  expect(app.accessibility("id:pulls:142")?.label).toBe(tip);
  expect(app.accessibility("id:row:142")?.label).toContain(tip);
  expect(app.accessibility("id:pulls:100")?.label).toBe("1 pull request, open");
  expect(app.shows("id:pulls:144")).toBe(false); // no pull requests: no marker
  await app.hover("id:pulls:142");
  await app.waitFor("id:pulls:142:tip");
  expect(app.texts()).toContain(tip);
});

test("the Display menu and the palette hide and show the marker, and the choice is kept", async () => {
  const { app } = await openIssues();
  await app.waitFor("id:pulls:142");
  await app.keyboard.press("d");
  await app.waitFor("id:display-menu");
  expect(app.accessibility("label:Pull requests")?.checked).toBe("true");
  await app.press("label:Pull requests");
  await app.keyboard.press("escape");
  await app.waitUntil(() => !app.shows("id:pulls:142"));
  expect(saved(app, "issues.fields.all").pulls).toBe(false);
  expect(app.accessibility("id:row:142")?.label).not.toContain("pull request");
  await viaPalette(app, "Show or hide the pull requests");
  await app.waitFor("id:pulls:142");
  expect(saved(app, "issues.fields.all").pulls).toBe(true);
});

test("a narrow list keeps the marker, as it keeps the blocker markers, and an old saved choice gets it by default", async () => {
  const { app } = await openIssues({ "issues.fields.all": JSON.stringify({ assignee: false, due: false, labels: true }) });
  await app.waitFor("id:pulls:142");
  const narrow = await openList({ width: 1000, height: 640, stand: createStandInClient(), storage: { "issues.view": "all", "issues.layout.all": "tree", "issues.fields.all": JSON.stringify({ assignee: true, due: true, labels: true, pulls: true }) } });
  await narrow.app.waitFor("id:row:142");
  expect(narrow.app.shows("id:due:142")).toBe(false);
  expect(narrow.app.shows("id:pulls:142")).toBe(true);
});

test("a Planning row and a Sprint card show the marker, and their names say it", async () => {
  const planning = await openPlanning({ ...WIDE, stand: createStandInClient() });
  await planning.app.waitFor("id:pulls:sprint:1/1");
  expect(planning.app.accessibility("id:pulls:sprint:1/1")?.label).toBe("1 pull request, declined");
  expect(planning.app.accessibility("id:row:sprint:1/1")?.label).toContain("1 pull request, declined");
  const sprint = await openSprint({ ...WIDE, stand: createStandInClient() });
  await sprint.app.waitFor("id:pulls:1");
  expect(sprint.app.accessibility("id:card:1")?.label).toContain("1 pull request, declined");
  await viaPalette(sprint.app, "Show or hide the pull requests");
  await sprint.app.waitUntil(() => !sprint.app.shows("id:pulls:1"));
});

test("the map's card shows the marker with its words", async () => {
  const { app } = await openIssues();
  await app.press("id:row:142");
  await app.keyboard.press("mod+5");
  await app.waitFor("id:map-card");
  await app.waitFor("id:pulls:142");
  expect(app.texts()).toContain("1 pull request, open");
});

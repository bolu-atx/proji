// The title bar: the project of the view on screen at the left, and the person who is signed in at the right.

import { expect, test } from "nsh/test";

import { sampleWorld } from "../boards/stand-in";
import { createStandInClient as createStandIn } from "./bridge-client";
import { sampleStatus } from "./sample-data";
import { openList } from "./test-driver";

type App = Awaited<ReturnType<typeof openList>>["app"];
const shows = (app: App, name: string) => app.waitUntil(() => app.accessibility("id:title-project")?.name === name);

test("the title bar shows the project of each view", async () => {
  const { app } = await openList({ stand: createStandIn(), storage: { "issues.view": "all", "boards.project": "APP", "boards.board.APP": "7" } });
  await shows(app, "All projects");
  await app.press("id:sidebar:project:2");
  await shows(app, "Operations");
  await app.keyboard.press("mod+4"); // the timeline takes the project of the Issues view
  await shows(app, "Operations");
  await app.keyboard.press("mod+2");
  await shows(app, "App");
  await app.keyboard.press("mod+3");
  await shows(app, "App");
  await app.keyboard.press("mod+1");
  await shows(app, "Operations");
  await app.press("id:sidebar:mine");
  await shows(app, "All projects");
});

test("the person who is signed in is at the right edge, with a name for screen readers", async () => {
  const { app } = await openList({ stand: createStandIn(), storage: { "issues.view": "all" } });
  await app.waitFor("id:title-account");
  expect(app.accessibility("id:title-account")?.label).toBe("Signed in as Test Person");
  const bar = app.layout("id:title-bar")!;
  const account = app.layout("id:title-account")!;
  const project = app.layout("id:title-project")!;
  expect(Math.abs(bar.x + bar.width - 8 - (account.x + account.width))).toBeLessThanOrEqual(1);
  expect(project.x + project.width).toBeLessThanOrEqual(account.x);
});

test("a long name is cut off and stays inside the window", async () => {
  const accountName = "A person with a name that goes on and on, far past the room that the title bar has for it";
  const { app } = await openList({ stand: createStandIn({ status: sampleStatus({ accountName }) }), storage: { "issues.view": "all" } });
  await app.waitUntil(() => app.texts().includes(accountName));
  const bar = app.layout("id:title-bar")!;
  const account = app.layout("id:title-account")!;
  expect(account.width).toBeLessThanOrEqual(256);
  expect(account.x + account.width).toBeLessThanOrEqual(bar.x + bar.width);
});

test("the name goes away when the status has no account name, and comes back", async () => {
  const stand = createStandIn({ status: sampleStatus() });
  const { app } = await openList({ stand, storage: { "issues.view": "all" } });
  await app.waitFor("id:title-account"); // the status has arrived, so "not shown" below is not just "not yet"
  await stand.setStatus(sampleStatus({ accountName: null }));
  await app.waitUntil(() => !app.shows("id:title-account"));
  await stand.setStatus(sampleStatus({ accountName: "Other Person" }));
  await app.waitUntil(() => app.accessibility("id:title-account")?.label === "Signed in as Other Person");
});

test("Settings keeps the project of the view behind it", async () => {
  const { app } = await openList({ stand: createStandIn(), storage: { "issues.view": "project:2" } });
  await shows(app, "Operations");
  await app.keyboard.press("mod+,");
  await app.waitFor("id:settings-screen");
  expect(app.accessibility("id:title-project")?.name).toBe("Operations");
});

test("a long project name and a long account name stay apart in the smallest window", async () => {
  const world = sampleWorld();
  const long = "A name that goes on and on, far past the room that the title bar of any window has for it, and then some more";
  world.projects = world.projects.map((project) => ({ ...project, name: long }));
  const stand = createStandIn({ boards: { world }, status: sampleStatus({ accountName: `${long}.` }) });
  const { app } = await openList({ stand, storage: { "boards.project": "APP", "boards.board.APP": "7" }, width: 1000, height: 640 });
  await app.keyboard.press("mod+2");
  await shows(app, long);
  await app.waitFor("id:title-account");
  const toggle = app.layout("id:sidebar-toggle")!;
  const project = app.layout("id:title-project")!;
  const account = app.layout("id:title-account")!;
  const bar = app.layout("id:title-bar")!;
  expect(project.width).toBeGreaterThan(100);
  expect(project.x).toBeGreaterThanOrEqual(toggle.x + toggle.width);
  expect(project.x + project.width).toBeLessThanOrEqual(account.x);
  expect(account.x + account.width).toBeLessThanOrEqual(bar.x + bar.width);
});

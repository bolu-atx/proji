// On a real Jira site with a permission (story 8.6) the title bar and every change menu say which site and project a change goes to, in
// Rust's words. With none, neither says anything.

import { expect, test } from "nsh/test";

import { createStandInClient } from "../issues/bridge-client";
import { openList } from "../issues/test-driver";

const NOTE = "Changes go to https://acme.atlassian.net, project APP.";
const BADGE = "Real changes: APP";
const real = () => createStandInClient({ changes: { available: { available: true, text: null, note: NOTE, badge: BADGE } } });

test("the title bar and each change menu say that changes go to a real site", async () => {
  const { app } = await openList({ stand: real(), width: 1600, storage: { "issues.view": "all" } });
  await app.waitFor("id:title-real");
  expect(app.texts()).toContain(BADGE);
  for (const [key, menu] of [["s", "status-menu"], ["a", "assignee-menu"], ["l", "labels-menu"], ["c", "comment-editor"]] as const) {
    await app.keyboard.press("j");
    await app.keyboard.press(key);
    await app.waitFor(`id:${menu}-real`);
    expect(app.accessibility(`id:${menu}-real`)?.name).toBe(NOTE);
    await app.keyboard.press("escape");
    if (app.shows(`id:${menu}`)) await app.keyboard.press("escape");
    await app.waitUntil(() => !app.shows(`id:${menu}`));
  }
});

test("an open menu and the title bar show another permission as soon as Rust says that it changed", async () => {
  const stand = real();
  const { app } = await openList({ stand, width: 1600, storage: { "issues.view": "all" } });
  await app.keyboard.press("j");
  await app.keyboard.press("s");
  await app.waitFor("id:status-menu-real");
  const note = "Changes go to https://acme.atlassian.net, project OPS.";
  await stand.fireChanges({ available: true, text: null, note, badge: "Real changes: OPS" });
  await app.waitUntil(() => app.accessibility("id:status-menu-real")?.name === note);
  expect(app.texts()).toContain("Real changes: OPS");
  expect(app.texts()).not.toContain(BADGE);
});

test("with a test server, or no permission, nothing says it", async () => {
  const { app } = await openList({ stand: createStandInClient(), width: 1600, storage: { "issues.view": "all" } });
  expect(app.shows("id:title-real")).toBe(false);
  await app.keyboard.press("j");
  await app.keyboard.press("s");
  await app.waitFor("id:status-menu");
  expect(app.shows("id:status-menu-real")).toBe(false);
});

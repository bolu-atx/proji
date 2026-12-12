// After a send that did not end `done`, a second Return in the same menu sends nothing: the highlight is back on the first row, which is another
// change than the one that was tried. The menu offers no more choices until it is opened again. In the real app with a stand-in session.

import { expect, test } from "nsh/test";

import { createStandInClient as createStandIn } from "../issues/bridge-client";
import { openList } from "../issues/test-driver";
import { answer, type ChangesCall } from "./stand-in";

const refused = (kind: "rejected" | "notSent" | "unclear") => ({ kind: "answer" as const, value: answer("143", kind, "Jira said no", "Nothing changed.") });
const openRefusing = (target: "changeStatus" | "assignIssue" | "changeLabel" | "changeParent", kind: "rejected" | "notSent" | "unclear") =>
  openList({ stand: createStandIn({ scripts: { [target]: refused(kind) } }), storage: { "issues.view": "all", "issues.layout.all": "tree" } });
const sends = (stand: { changes: { calls: readonly ChangesCall[] } }) =>
  stand.changes.calls.filter((c) => c.name === "changeStatus" || c.name === "assignIssue" || c.name === "assignToMe" || c.name === "unassignIssue" || c.name === "changeLabel" || c.name === "changeParent").map((c) => c.name);

const MENUS = [
  { key: "s", menu: "status", target: "changeStatus", row: "label:Start progress" },
  { key: "a", menu: "assignee", target: "assignIssue", row: "label:Ada Lovelace" },
  { key: "l", menu: "labels", target: "changeLabel", row: "label:Add the label urgent" },
  { key: "p", menu: "parent", target: "changeParent", row: "label:Set the parent to APP-51" },
] as const;

for (const { key, menu, target, row } of MENUS) {
  for (const kind of ["rejected", "notSent", "unclear"] as const) {
    test(`${menu}: after a ${kind} answer, Return sends nothing until the menu is opened again`, async () => {
      const { app, stand } = await openRefusing(target, kind);
      await app.press("id:row:143");
      await app.keyboard.press(key);
      await app.waitFor(row);
      await app.press(row);
      await app.waitFor(`id:${menu}-result`);
      await app.waitFor(row); // the status menu reads its list again after `notSent`
      await app.keyboard.press("enter");
      await app.keyboard.press("enter");
      await app.keyboard.press("escape");
      await app.waitUntil(() => !app.shows(`id:${menu}-menu`));
      expect(sends(stand)).toEqual([target]);
      // Opened again, the person can choose.
      await app.keyboard.press(key);
      await app.waitFor(row);
      await app.press(row);
      await app.waitUntil(() => sends(stand).length === 2);
    });
  }
}

// The actions of the relationships and of back and forward (relations-actions.ts), as plain data: the list passes the
// checks, the keys are free in every context, and an action is enabled only when there is something to do.
// NONE OF THESE TESTS HAS BEEN RUN.

import { expect, test } from "nsh/test";

import { appActions } from "../app-actions";
import { checkActions } from "../shortcuts/check";
import { canRunNow } from "../shortcuts/plan";
import { issueActions, type IssueControls } from "./issue-actions";
import { relationsActions, type RelationsControls } from "./relations-actions";

const calls: string[] = [];
const on = { value: true };
const relations: RelationsControls = {
  focusRelations: () => calls.push("focus"),
  canFocusRelations: () => on.value,
  moveActive: (step) => calls.push(`move:${step}`),
  openActive: () => calls.push("open"),
  canOpenActive: () => on.value,
  leave: () => calls.push("leave"),
  back: () => calls.push("back"),
  forward: () => calls.push("forward"),
  canBack: () => on.value,
  canForward: () => on.value,
  openParent: () => calls.push("parent"),
  canOpenParent: () => on.value,
  openFirstChild: () => calls.push("child"),
  canOpenFirstChild: () => on.value,
  openFirstBlocker: () => calls.push("blocker"),
  canOpenFirstBlocker: () => on.value,
};
const nothing = () => {};
const issues: IssueControls = {
  move: nothing, toggle: nothing, right: nothing, left: nothing, openAll: nothing, closeAll: nothing, setLayout: nothing, toggleLayout: nothing, goTo: nothing,
  showList: nothing, showGantt: nothing, reload: nothing, sortBy: nothing, reverseSort: nothing, openFilter: nothing, clearFilters: nothing, hasFilters: () => true, openDisplay: nothing, setGroup: nothing, toggleField: nothing, canDisplay: () => true, syncNow: nothing,
  openInJira: nothing, copyKey: nothing, copyLink: nothing, openPull: nothing, hasIssue: () => true, hasTarget: () => true, canToggle: () => true, canSync: () => true, openDetails: nothing,
  closeDetails: nothing, canRefresh: () => true,
};
const layout = { toggleSidebar() {}, toggleDetails() {}, movePane() {}, canResize: () => true, resize() {}, resetSidebar() {} };
const setup = { isChecking: () => false, start() {} };
const list = [...appActions(layout, setup), ...issueActions(issues), ...relationsActions(relations)];
const byId = (id: string) => list.find((a) => a.id === id)!;

test("the whole list passes every check with the relationship actions: no duplicate IDs, valid keys, no conflicts in any context", () => {
  expect(checkActions(list)).toEqual([]);
});

test("the cursor's keys exist only in the relations context, so the pane keeps its arrow keys everywhere else", () => {
  for (const id of ["relations.next", "relations.previous", "relations.open", "relations.leave"]) expect(byId(id).contexts).toEqual(["relations"]);
  expect(byId("relations.next").keys).toEqual(["j", "down"]);
  expect(byId("relations.previous").keys).toEqual(["k", "up"]);
  expect(byId("relations.open").keys).toEqual(["enter"]);
  expect(byId("relations.leave").keys).toEqual(["escape"]);
  expect(byId("details.back").contexts).toEqual(["details", "timeline", "planning", "sprint"]); // the next Esc, one step further out
  expect(byId("relations.next").repeat).toBe(true);
  expect(byId("relations.open").repeat).not.toBe(true);
});

test("r works in the list, the details and the relationships. Cmd+[ and Cmd+] are global. The three palette actions have no key", () => {
  expect(byId("relations.focus").keys).toEqual(["r"]);
  expect(byId("relations.focus").contexts).toEqual(["list", "timeline", "planning", "sprint", "map", "details", "relations"]);
  expect(byId("nav.back").keys).toEqual(["mod+["]);
  expect(byId("nav.forward").keys).toEqual(["mod+]"]);
  expect(byId("nav.back").label).toBe("Go back");
  expect(byId("nav.forward").label).toBe("Go forward");
  for (const id of ["relations.openParent", "relations.openFirstChild", "relations.openFirstBlocker"]) {
    expect(byId(id).keys).toEqual([]);
    expect(byId(id).contexts).toEqual(["list", "timeline", "planning", "sprint", "map", "details", "relations"]);
  }
});

test("Open in Jira and Copy issue key also work while the relationships have the focus", () => {
  for (const id of ["issue.openInJira", "issue.copyKey", "issue.copyLink"]) expect(byId(id).contexts).toEqual(["list", "timeline", "planning", "sprint", "map", "details", "relations"]);
});

test("each action is disabled when there is nothing to do, and runs the same function by key, mouse or palette", () => {
  for (const id of ["relations.focus", "relations.open", "nav.back", "nav.forward", "relations.openParent", "relations.openFirstChild", "relations.openFirstBlocker"]) {
    on.value = false;
    expect(byId(id).enabled!()).toBe(false);
    on.value = true;
    expect(byId(id).enabled!()).toBe(true);
  }
  calls.length = 0;
  byId("relations.next").run();
  byId("relations.previous").run();
  byId("relations.openParent").run();
  byId("relations.openFirstChild").run();
  byId("relations.openFirstBlocker").run();
  expect(calls).toEqual(["move:1", "move:-1", "parent", "child", "blocker"]);
});

test("an action can run only in the contexts it lists", () => {
  expect(canRunNow(byId("relations.next"), "relations", null)).toBe(true);
  expect(canRunNow(byId("relations.next"), "details", null)).toBe(false);
  expect(canRunNow(byId("relations.next"), "list", null)).toBe(false);
  expect(canRunNow(byId("nav.back"), "list", null)).toBe(true); // global
  expect(canRunNow(byId("relations.openParent"), "list", null)).toBe(true);
});

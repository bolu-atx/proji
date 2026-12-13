// The list's actions in the one action list. NONE OF THESE TESTS HAS BEEN RUN.
import { expect, test } from "nsh/test";

import { appActions } from "../app-actions";
import { checkActions } from "../shortcuts/check";
import { issueActions, type IssueControls } from "./issue-actions";

const calls: string[] = [];
const controls: IssueControls = {
  move: (step) => calls.push(`move:${step}`),
  toggle: () => calls.push("toggle"),
  right: () => calls.push("right"),
  left: () => calls.push("left"),
  openAll: () => calls.push("openAll"),
  closeAll: () => calls.push("closeAll"),
  setLayout: (layout) => calls.push(`layout:${layout}`),
  toggleLayout: () => calls.push("layout"),
  goTo: (view) => calls.push(`go:${view}`),
  showList: () => calls.push("show"),
  showGantt: () => calls.push("gantt"),
  reload: () => calls.push("reload"),
  sortBy: (key) => calls.push(`sort:${key}`),
  reverseSort: () => calls.push("reverse"),
  openFilter: () => calls.push("filter"),
  openDisplay: () => calls.push("display"),
  setGroup: (group) => calls.push(`group:${group}`),
  toggleField: (field) => calls.push(`field:${field}`),
  canDisplay: () => true,
  clearFilters: () => calls.push("clear"),
  hasFilters: () => true,
  syncNow: () => calls.push("sync"),
  openInJira: () => calls.push("open"),
  copyKey: () => calls.push("copy"),
  copyLink: () => calls.push("link"),
  openPull: () => calls.push("pull"),
  hasIssue: () => true,
  hasTarget: () => true,
  canToggle: () => true,
  canSync: () => true,
  openDetails: () => calls.push("details"),
  closeDetails: () => calls.push("back"),
  canRefresh: () => true,
};
const layout = { toggleSidebar() {}, toggleDetails() {}, movePane() {}, canResize: () => true, resize() {}, resetSidebar() {} };
const setup = { isChecking: () => false, start() {} };

test("the app's list with the issue actions passes every check: no duplicate IDs, valid keys, no conflicts", () => {
  expect(checkActions([...appActions(layout, setup), ...issueActions(controls)])).toEqual([]);
});

test("every action the story names exists, with the keys, contexts and key repeat of docs/shortcuts.md", () => {
  const list = new Map(issueActions(controls).map((a) => [a.id, a]));
  const keys = (id: string) => list.get(id)?.keys;
  expect(keys("view.issues")).toEqual(["mod+1"]);
  expect(keys("view.mine")).toEqual(["g i"]);
  expect(keys("view.all")).toEqual(["g a"]);
  expect(keys("list.next")).toEqual(["j", "down"]);
  expect(keys("list.previous")).toEqual(["k", "up"]);
  expect(keys("list.toggle")).toEqual(["space"]);
  expect(keys("list.right")).toEqual(["right"]);
  expect(keys("list.left")).toEqual(["left"]);
  expect(keys("list.layout")).toEqual(["t"]);
  expect(keys("issue.openInJira")).toEqual(["o"]);
  expect(keys("issue.copyKey")).toEqual(["y", "mod+shift+c"]);
  expect(keys("issue.copyLink")).toEqual(["shift+y"]);
  expect(keys("issue.openPull")).toEqual(["shift+o"]);
  for (const id of ["list.openAll", "list.closeAll"]) expect(keys(id)).toEqual([]); // no shortcut yet
  // Story 4.3: only "Filter issues" has a key. `f` is free: no other action uses it, and `g` is the only sequence.
  expect(keys("list.filter")).toEqual(["f"]);
  expect(list.get("list.filter")?.label).toBe("Filter issues");
  expect(list.get("list.filter")?.contexts).toEqual(["list", "timeline", "planning", "sprint", "map"]);
  for (const id of ["list.filter.clear", "list.sort.updated", "list.sort.created", "list.sort.priority", "list.sort.key", "list.sort.reverse"]) {
    expect(keys(id)).toEqual([]);
    expect(list.get(id)?.contexts).toEqual(id === "list.filter.clear" ? ["list", "timeline", "planning", "sprint", "map"] : ["list"]);
  }
  // Story 7.4: "Display" has `d`. The three fields have no keys. The timeline has no choice.
  expect(keys("list.display")).toEqual(["d"]);
  for (const id of ["list.display", "list.show.assignee", "list.show.due", "list.show.labels", "list.show.pulls"]) expect(list.get(id)?.contexts).toEqual(["list", "planning", "sprint"]);
  for (const id of ["list.show.assignee", "list.show.due", "list.show.labels", "list.show.pulls"]) expect(keys(id)).toEqual([]);
  // Story 7.5: the two new sorts and the six groupings have no keys. They are in the list only.
  for (const id of ["list.sort.due", "list.sort.assignee", "list.group.status", "list.group.assignee", "list.group.reporter", "list.group.epic", "list.group.due", "list.group.label"]) {
    expect(keys(id)).toEqual([]);
    expect(list.get(id)?.contexts).toEqual(["list"]);
  }
  expect(list.get("list.sort.updated")?.label).toBe("Sort by updated");
  expect(list.get("list.sort.reverse")?.label).toBe("Reverse the sort order");
  expect(list.get("list.filter.clear")?.label).toBe("Clear filters");
  expect(keys("sync.now")).toEqual(["mod+r"]);
  expect(list.get("sync.now")?.label).toBe("Sync now");
  expect(list.get("sync.now")?.contexts).toEqual(["global"]);
  expect(list.get("sync.now")?.repeat).toBeUndefined(); // holding Cmd+R does not repeat
  expect(list.get("issue.openInJira")?.contexts).toEqual(["list", "timeline", "planning", "sprint", "map", "details", "relations"]);
  expect(list.get("issue.copyKey")?.contexts).toEqual(["list", "timeline", "planning", "sprint", "map", "details", "relations"]);
  expect(list.get("issue.copyLink")?.contexts).toEqual(["list", "timeline", "planning", "sprint", "map", "details", "relations"]);
  expect(list.get("issue.copyLink")?.label).toBe("Copy issue link");
  // Only movement repeats: holding Cmd+R does not start more syncs.
  expect([...list.values()].filter((a) => a.repeat === true).map((a) => a.id).sort()).toEqual(["list.next", "list.previous"]);
  // Space leaves a focused button alone: no `forFocus`.
  expect([...list.values()].some((a) => a.forFocus === true)).toBe(false);
});

test("each action calls its control", () => {
  calls.length = 0;
  for (const action of issueActions(controls)) action.run();
  expect(calls).toEqual([
    "show", "gantt", "go:mine", "go:all", "move:1", "move:-1", "details", "toggle", "right", "left", "layout", "layout:tree", "layout:status", "openAll", "closeAll", "filter", "clear", "display", "field:assignee", "field:due", "field:labels", "field:pulls", "sort:updated", "sort:created", "sort:priority", "sort:key", "sort:due", "sort:assignee", "group:status", "group:assignee", "group:reporter", "group:epic", "group:due", "group:label", "reverse", "reload", "open", "pull", "copy", "link", "sync", "back",
  ]);
});

test("an action is off when it cannot run: no issue, nothing to open, a sync that runs", () => {
  const off = issueActions({ ...controls, hasIssue: () => false, hasTarget: () => false, canToggle: () => false, canSync: () => false, canRefresh: () => false, hasFilters: () => false });
  const enabled = (id: string) => off.find((a) => a.id === id)?.enabled?.() ?? true;
  expect(enabled("issue.openInJira")).toBe(false);
  expect(enabled("issue.copyKey")).toBe(false);
  expect(enabled("issue.copyLink")).toBe(false);
  expect(enabled("list.toggle")).toBe(false);
  expect(enabled("sync.now")).toBe(false);
  expect(enabled("list.next")).toBe(true);
  expect(enabled("details.open")).toBe(false);
  // "Clear filters" is on only while a filter is on. The sorts and "Filter issues" always can run.
  expect(enabled("list.filter.clear")).toBe(false);
  expect(enabled("list.filter")).toBe(true);
  expect(enabled("list.sort.priority")).toBe(true);
});

test("Sync now can still run to refresh the open issue while no sync can start", () => {
  const sync = (canSync: boolean, canRefresh: boolean) =>
    issueActions({ ...controls, canSync: () => canSync, canRefresh: () => canRefresh }).find((a) => a.id === "sync.now")!.enabled!();
  expect(sync(false, true)).toBe(true); // a full sync runs or is queued, an issue is open
  expect(sync(true, false)).toBe(true);
  expect(sync(false, false)).toBe(false);
});

test("Enter opens the details from the list, and Esc goes back from the details", () => {
  const list = new Map(issueActions(controls).map((a) => [a.id, a]));
  expect(list.get("details.open")).toMatchObject({ keys: ["enter"], contexts: ["list", "timeline", "planning", "sprint", "map"], label: "Open issue details" });
  expect(list.get("details.back")).toMatchObject({ keys: ["escape"], contexts: ["details", "timeline", "planning", "sprint"] });
  expect(list.get("details.open")?.forFocus).toBeUndefined();
});

test("the display actions run their controls, and are off when there is nothing to choose for", () => {
  calls.length = 0;
  for (const id of ["list.display", "list.show.assignee", "list.show.due", "list.show.labels", "list.show.pulls"]) issueActions(controls).find((a) => a.id === id)!.run();
  expect(calls).toEqual(["display", "field:assignee", "field:due", "field:labels", "field:pulls"]);
  const off = issueActions({ ...controls, canDisplay: () => false });
  for (const id of ["list.display", "list.show.assignee", "list.show.due", "list.show.labels", "list.show.pulls"]) expect(off.find((a) => a.id === id)!.enabled!()).toBe(false);
});

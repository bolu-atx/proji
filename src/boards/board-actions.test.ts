// The actions of Planning and Sprint in the one action list. NONE OF THESE TESTS HAS BEEN RUN.
import { expect, test } from "nsh/test";

import { appActions } from "../app-actions";
import { issueActions, type IssueControls } from "../issues/issue-actions";
import { checkActions } from "../shortcuts/check";
import { timelineActions } from "../timeline/timeline-actions";
import { boardActions, type BoardControls } from "./board-actions";

const calls: string[] = [];
const note = (name: string) => () => void calls.push(name);
const issue: IssueControls = {
  move: note("move"), toggle: note("toggle"), right: note("right"), left: note("left"), openAll: note("openAll"), closeAll: note("closeAll"),
  setLayout: note("layout"), toggleLayout: note("layout"), goTo: note("go"), showList: note("list"), showGantt: note("gantt"), reload: note("reload"),
  sortBy: note("sort"), reverseSort: note("reverse"), openFilter: note("filter"), clearFilters: note("clear"), hasFilters: () => true,
  syncNow: note("sync"), openInJira: note("open"), copyKey: note("copy"), hasIssue: () => true, hasTarget: () => true, canToggle: () => true, canSync: () => true,
  openDetails: note("details"), closeDetails: note("back"), canRefresh: () => true,
};
const boards: BoardControls = {
  showPlanning: note("planning"), showSprint: note("sprint"), chooseBoard: note("board"), chooseProject: note("project"), refreshBoard: note("refresh"),
  hasBoard: () => true, hasProjects: () => true, stepSprint: (by) => calls.push(`step${by}`), canStepSprint: () => true,
};
const layout = { toggleSidebar() {}, movePane() {}, canResize: () => true, resize() {} };
const setup = { isChecking: () => false, start() {} };
const timeline = { panEarlier() {}, panLater() {}, zoomIn() {}, zoomOut() {}, today() {}, toSelected() {}, toggleBlockers() {}, toggleNoDates() {}, nameWider() {}, nameNarrower() {}, hasIssue: () => true };
const all = () => [...appActions(layout, setup), ...issueActions(issue), ...boardActions(boards), ...timelineActions(timeline)];

test("the list with Planning and Sprint passes every check: no duplicate IDs, valid keys, no key used twice in one context", () => {
  expect(checkActions(all())).toEqual([]);
});

test("Planning and Sprint have the keys and contexts of docs/views.md", () => {
  const list = new Map(all().map((a) => [a.id, a]));
  expect(list.get("view.planning")?.keys).toEqual(["mod+2", "g p"]);
  expect(list.get("view.sprint")?.keys).toEqual(["mod+3", "g s"]);
  expect(list.get("view.planning")?.contexts).toEqual(["global"]);
  expect(list.get("board.choose")?.contexts).toEqual(["planning", "sprint"]);
  expect(list.get("board.refresh")?.keys).toEqual([]); // the palette and the button
  expect(list.get("sprint.next")?.contexts).toEqual(["sprint"]);
});

test("the list's keys, filter, details and issue actions also work in Planning and Sprint", () => {
  const list = new Map(all().map((a) => [a.id, a]));
  for (const id of ["list.next", "list.previous", "list.right", "list.left", "list.filter", "list.filter.clear", "details.open", "details.back", "issue.openInJira", "issue.copyKey"]) {
    expect(list.get(id)?.contexts).toContain("planning");
    expect(list.get(id)?.contexts).toContain("sprint");
  }
  for (const id of ["list.toggle", "list.openAll", "list.closeAll"]) {
    expect(list.get(id)?.contexts).toContain("planning");
    expect(list.get(id)?.contexts).not.toContain("sprint");
  }
});

test("each action runs its control", () => {
  calls.length = 0;
  for (const a of boardActions(boards)) a.run();
  expect(calls).toEqual(["planning", "sprint", "board", "project", "refresh", "step1", "step-1"]);
});

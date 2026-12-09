// The actions of Planning and Sprint in the one action list. NONE OF THESE TESTS HAS BEEN RUN.
import { menuNumberActions } from "../ui/menu-numbers";
import { expect, test } from "nsh/test";

import { appActions } from "../app-actions";
import { issueActions, type IssueControls } from "../issues/issue-actions";
import { checkActions } from "../shortcuts/check";
import { timelineActions } from "../timeline/timeline-actions";
import { boardActions, columnActions, moveActions, type BoardControls, type ColumnControls, type MoveControls } from "./board-actions";

const calls: string[] = [];
const note = (name: string) => () => void calls.push(name);
const issue: IssueControls = {
  move: note("move"), toggle: note("toggle"), right: note("right"), left: note("left"), openAll: note("openAll"), closeAll: note("closeAll"),
  setLayout: note("layout"), toggleLayout: note("layout"), goTo: note("go"), showList: note("list"), showGantt: note("gantt"), reload: note("reload"),
  sortBy: note("sort"), reverseSort: note("reverse"), openFilter: note("filter"), clearFilters: note("clear"), hasFilters: () => true, openDisplay: note("display"), setGroup: note("group"), toggleField: note("field"), canDisplay: () => true,
  syncNow: note("sync"), openInJira: note("open"), copyKey: note("copy"), copyLink: note("link"), openPull: note("pull"), hasIssue: () => true, hasTarget: () => true, canToggle: () => true, canSync: () => true,
  openDetails: note("details"), closeDetails: note("back"), canRefresh: () => true,
};
const boards: BoardControls = {
  showPlanning: note("planning"), showSprint: note("sprint"), chooseBoard: note("board"), chooseProject: note("project"), refreshBoard: note("refresh"),
  hasBoard: () => true, hasProjects: () => true, stepSprint: (by) => calls.push(`step${by}`), canStepSprint: () => true, toggleByPerson: note("byPerson"), resetLaneWidth: note("laneReset"), canByPerson: () => true,
  toggleHide: (what) => calls.push(`hide ${what}`), canHide: () => true,
};
const layout = { toggleSidebar() {}, toggleDetails() {}, movePane() {}, canResize: () => true, resize() {}, resetSidebar() {} };
const setup = { isChecking: () => false, start() {} };
const timeline = { panEarlier() {}, panLater() {}, zoomIn() {}, zoomOut() {}, today() {}, toSelected() {}, toggleBlockers() {}, toggleNoDates() {}, nameWider() {}, nameNarrower() {}, resetNames() {}, hasIssue: () => true };
const moves: MoveControls = {
  toggleSelect: note("select"), canToggleSelect: () => true, openMoveTo: note("moveTo"), canMoveTo: () => true,
  moveUp: note("up"), moveDown: note("down"), moveFirst: note("first"), moveLast: note("last"), canMove: () => true,
  canResultCheck: () => true, canResultClose: () => true, canResultDismiss: () => true,
  resultCheck: note("resultCheck"), resultClose: note("resultClose"), resultDismiss: note("resultDismiss"),
};
const columns: ColumnControls = { openColumn: note("column"), canColumn: () => true };
const all = () => [...appActions(layout, setup), ...issueActions(issue), ...boardActions(boards), ...moveActions(moves), ...columnActions(columns), ...menuNumberActions(), ...timelineActions(timeline)];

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
  expect(list.get("sprint.lane.reset")?.contexts).toEqual(["sprint"]);
  expect(list.get("sprint.lane.reset")?.keys).toEqual([]);
  expect(list.get("board.byPerson")?.contexts).toEqual(["planning", "sprint"]); // one action for both, and no key
  expect(list.get("board.byPerson")?.keys).toEqual([]);
  for (const id of ["plan.hideIssues", "plan.hideEpics"]) {
    expect(list.get(id)?.contexts).toEqual(["planning"]);
    expect(list.get(id)?.keys).toEqual([]);
  }
});

test("the list's keys, filter, details and issue actions also work in Planning and Sprint", () => {
  const list = new Map(all().map((a) => [a.id, a]));
  for (const id of ["list.next", "list.previous", "list.right", "list.left", "list.filter", "list.filter.clear", "details.open", "details.back", "issue.openInJira", "issue.copyKey", "issue.copyLink"]) {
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
  expect(calls).toEqual(["planning", "sprint", "board", "project", "refresh", "byPerson", "hide issues", "hide epics", "laneReset", "step1", "step-1"]);
});

test("the column move has its key, only in Sprint, and runs its control", () => {
  const list = new Map(all().map((a) => [a.id, a]));
  expect(list.get("sprint.column")?.keys).toEqual(["m"]);
  expect(list.get("sprint.column")?.contexts).toEqual(["sprint"]);
  calls.length = 0;
  for (const a of columnActions(columns)) a.run();
  expect(calls).toEqual(["column"]);
});

test("no move action repeats: holding a key must never send again", () => {
  // `plan.ts` only repeats an action with `repeat: true` (the key binding gets `repeat: false`
  // otherwise, so holding the key fires once). Every action that can send a move is listed here.
  for (const a of [...moveActions(moves), ...columnActions(columns)]) {
    expect(a.repeat ?? false).toBe(false);
  }
});

test("the move result's check, close and dismiss are actions, with no key, only in Planning, and run their control", () => {
  const list = new Map(all().map((a) => [a.id, a]));
  for (const id of ["plan.resultCheck", "plan.resultClose", "plan.resultDismiss"]) {
    expect(list.get(id)?.keys).toEqual([]); // the palette and the banner's buttons: no key is taken
    expect(list.get(id)?.contexts).toEqual(["planning"]);
  }
  calls.length = 0;
  list.get("plan.resultCheck")!.run();
  list.get("plan.resultClose")!.run();
  list.get("plan.resultDismiss")!.run();
  expect(calls).toEqual(["resultCheck", "resultClose", "resultDismiss"]);
});

test("the move result's actions are disabled while a change works on that ID, and without a result", () => {
  const off = { canResultCheck: () => false, canResultClose: () => false, canResultDismiss: () => false };
  const list = new Map(moveActions({ ...moves, ...off }).map((a) => [a.id, a]));
  for (const id of ["plan.resultCheck", "plan.resultClose", "plan.resultDismiss"]) {
    expect(list.get(id)?.enabled?.()).toBe(false);
  }
});

test("the move actions have their keys, only in Planning, and run their control", () => {
  const list = new Map(all().map((a) => [a.id, a]));
  expect(list.get("plan.select")?.keys).toEqual(["x"]);
  expect(list.get("plan.moveTo")?.keys).toEqual(["m"]);
  expect(list.get("plan.moveUp")?.keys).toEqual(["shift+up"]);
  expect(list.get("plan.moveDown")?.keys).toEqual(["shift+down"]);
  expect(list.get("plan.moveFirst")?.keys).toEqual(["shift+home"]);
  expect(list.get("plan.moveLast")?.keys).toEqual(["shift+end"]);
  for (const id of ["plan.select", "plan.moveTo", "plan.moveUp", "plan.moveDown", "plan.moveFirst", "plan.moveLast", "plan.resultCheck", "plan.resultClose", "plan.resultDismiss"]) {
    expect(list.get(id)?.contexts).toEqual(["planning"]);
  }
  calls.length = 0;
  for (const a of moveActions(moves)) a.run();
  expect(calls).toEqual(["select", "moveTo", "up", "down", "first", "last", "resultCheck", "resultClose", "resultDismiss"]);
});

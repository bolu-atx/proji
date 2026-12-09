// The timeline's actions in the one action list. NONE OF THESE TESTS HAS BEEN RUN.
import { expect, test } from "nsh/test";

import { appActions } from "../app-actions";
import { issueActions, type IssueControls } from "../issues/issue-actions";
import { checkActions } from "../shortcuts/check";
import { timelineActions, type TimelineControls } from "./timeline-actions";

const calls: string[] = [];
const note = (name: string) => () => void calls.push(name);
const timeline: TimelineControls = {
  panEarlier: note("earlier"),
  panLater: note("later"),
  zoomIn: note("in"),
  zoomOut: note("out"),
  today: note("today"),
  toSelected: note("selected"),
  toggleBlockers: note("blockers"),
  toggleNoDates: note("nodates"),
  nameWider: note("wider"),
  resetNames: note("reset names"),
  nameNarrower: note("narrower"),
  hasIssue: () => true,
};
const issue: IssueControls = {
  move: note("move"), toggle: note("toggle"), right: note("right"), left: note("left"), openAll: note("openAll"), closeAll: note("closeAll"),
  setLayout: note("layout"), toggleLayout: note("layout"), goTo: note("go"), showList: note("list"), showGantt: note("gantt"), reload: note("reload"),
  sortBy: note("sort"), reverseSort: note("reverse"), openFilter: note("filter"), clearFilters: note("clear"), hasFilters: () => true, openDisplay: note("display"), setGroup: note("group"), toggleField: note("field"), canDisplay: () => true,
  syncNow: note("sync"), openInJira: note("open"), copyKey: note("copy"), copyLink: note("link"), openPull: note("pull"), hasIssue: () => true, hasTarget: () => true, canToggle: () => true, canSync: () => true,
  openDetails: note("details"), closeDetails: note("back"), canRefresh: () => true,
};
const layout = { toggleSidebar() {}, toggleDetails() {}, movePane() {}, canResize: () => true, resize() {}, resetSidebar() {} };
const setup = { isChecking: () => false, start() {} };
const all = () => [...appActions(layout, setup), ...issueActions(issue), ...timelineActions(timeline)];

test("the app's list with the timeline's actions passes every check: no duplicate IDs, valid keys, no conflicts", () => {
  expect(checkActions(all())).toEqual([]);
});

test("each timeline action has the keys, context and repeat of docs/timeline.md", () => {
  const list = new Map(all().map((a) => [a.id, a]));
  const keys = (id: string) => list.get(id)?.keys;
  expect(keys("timeline.pan.earlier")).toEqual(["shift+left"]);
  expect(keys("timeline.pan.later")).toEqual(["shift+right"]);
  expect(keys("timeline.zoom.out")).toEqual(["minus"]);
  expect(keys("timeline.zoom.in")).toEqual(["plus"]); // the key that types `=`
  expect(keys("timeline.today")).toEqual(["."]);
  expect(keys("timeline.toSelected")).toEqual(["z"]);
  expect(keys("timeline.blockers")).toEqual(["b"]);
  expect(keys("timeline.noDates")).toEqual([]); // no shortcut: the palette and the button
  expect(keys("view.gantt")).toEqual(["mod+4", "g t"]);
  expect(list.get("view.gantt")?.contexts).toEqual(["global"]);
  for (const id of ["timeline.pan.earlier", "timeline.pan.later", "timeline.zoom.out", "timeline.today"]) expect(list.get(id)?.contexts).toEqual(["timeline"]);
  expect(list.get("timeline.pan.later")?.repeat).toBe(true);
  expect(list.get("timeline.zoom.in")?.repeat).toBeUndefined();
});

test("the list's tree, filter, details and issue actions also work in the timeline, and `t` does not", () => {
  const list = new Map(all().map((a) => [a.id, a]));
  for (const id of ["list.next", "list.previous", "list.toggle", "list.right", "list.left", "list.openAll", "list.closeAll", "list.filter", "list.filter.clear", "details.open", "issue.openInJira", "issue.copyKey", "issue.copyLink"]) {
    expect(list.get(id)?.contexts).toContain("timeline");
    expect(list.get(id)?.contexts).toContain(id.startsWith("issue.") ? "details" : "list");
  }
  for (const id of ["list.layout", "list.layout.tree", "list.layout.status", "list.sort.key"]) expect(list.get(id)?.contexts).not.toContain("timeline");
  // Only the list's actions are listed once: no copy for the timeline.
  expect(all().filter((a) => a.keys.includes("j")).length).toBe(1);
  expect(all().filter((a) => a.keys.includes("t")).length).toBe(1);
});

test("the timeline's actions run the functions of its state", () => {
  calls.length = 0;
  const list = new Map(all().map((a) => [a.id, a]));
  for (const [id, call] of [
    ["timeline.pan.earlier", "earlier"],
    ["timeline.pan.later", "later"],
    ["timeline.zoom.in", "in"],
    ["timeline.zoom.out", "out"],
    ["timeline.today", "today"],
    ["timeline.toSelected", "selected"],
    ["timeline.blockers", "blockers"],
    ["timeline.noDates", "nodates"],
    ["timeline.names.wider", "wider"],
    ["timeline.names.narrower", "narrower"],
    ["timeline.names.reset", "reset names"],
  ] as const) {
    list.get(id)!.run();
    expect(calls[calls.length - 1]).toBe(call);
  }
});

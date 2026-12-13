// The change actions in the one action list (stories 8.1 to 8.3), as plain data: the list passes the checks with every other action, the keys are
// free in every context where they work, and each action is enabled only when there is something to do.

import { expect, test } from "nsh/test";

import { appActions } from "../app-actions";
import { boardActions, type BoardControls } from "../boards/board-actions";
import { findActions, type FindControls } from "../find/find-actions";
import { issueActions, type IssueControls } from "../issues/issue-actions";
import { relationsActions, type RelationsControls } from "../issues/relations-actions";
import type { Layer } from "../shortcuts/action";
import { checkActions } from "../shortcuts/check";
import { canRunNow } from "../shortcuts/plan";
import { timelineActions } from "../timeline/timeline-actions";
import { changeActions, type ChangeControls } from "./changes-actions";

/** Controls that are always on. The checks never call them. */
const any = <T,>() => new Proxy({}, { get: () => () => true }) as T;
const calls: string[] = [];
const on = { post: true, target: true, cancel: true, check: true, close: true, dismiss: true, comment: true };
const controls: ChangeControls = {
  openStatus: () => calls.push("status"),
  openAssignee: () => calls.push("assignee"),
  openLabels: () => calls.push("labels"),
  openParent: () => calls.push("parent"),
  openComment: () => calls.push("comment"),
  openList: () => calls.push("list"),
  hasTarget: () => on.target,
  commentOpen: () => on.comment,
  canPost: () => on.post,
  post: () => calls.push("post"),
  screenOpen: () => true,
  escape: () => calls.push("escape"),
  cancel: () => calls.push("cancel"),
  canCancel: () => on.cancel,
  check: () => calls.push("check"),
  askClose: () => calls.push("close"),
  dismiss: () => calls.push("dismiss"),
  canCheck: () => on.check,
  canClose: () => on.close,
  canDismiss: () => on.dismiss,
};
const layout = { toggleSidebar() {}, toggleDetails() {}, movePane() {}, canResize: () => true, resize() {}, resetSidebar() {} };
const setup = { isChecking: () => false, start() {} };
const everything = () => [
  ...appActions(layout, setup),
  ...issueActions(any<IssueControls>()),
  ...boardActions(any<BoardControls>()),
  ...relationsActions(any<RelationsControls>()),
  ...timelineActions(any()),
  ...findActions(any<FindControls>()),
  ...changeActions(controls),
];

test("the whole action list passes every check with the change actions in it", () => {
  expect(checkActions(everything())).toEqual([]);
});

test("s, a, l, p and c are single keys in the list, planning, sprint, timeline, details and relations, and nothing else uses them there", () => {
  const list = new Map(changeActions(controls).map((a) => [a.id, a]));
  const issueContexts = ["list", "timeline", "planning", "sprint", "details", "relations"];
  for (const [id, key] of [["changes.status", "s"], ["changes.assignee", "a"], ["changes.labels", "l"], ["changes.parent", "p"], ["changes.comment", "c"]] as const) {
    expect(list.get(id)?.keys).toEqual([key]);
    // a, p and c also work on the relation map's node; s and l are the map's scope and pan keys there.
    const map = id === "changes.status" || id === "changes.labels" ? [] : ["map"];
    expect(list.get(id)?.contexts).toEqual([...issueContexts, ...map]);
  }
  // No other action has the plain key in one of those contexts. `g a` and `g s` are sequences that start with `g`: they do not collide.
  const others = everything().filter((a) => !a.id.startsWith("changes."));
  for (const key of ["s", "a", "l", "p", "c"]) expect(others.filter((a) => a.keys.includes(key)).map((a) => a.id)).toEqual([]);
});

test("Cmd+Enter posts: a global action that the change layer allows, enabled only while a post can start", () => {
  const post = changeActions(controls).find((a) => a.id === "changes.post")!;
  expect(post.keys).toEqual(["mod+enter"]);
  expect(post.contexts).toEqual(["global"]);
  // The key is pressed while the editor's text field has the focus: it fires while typing.
  expect(post.when).toBe("always");
  const layer: Layer = { id: "changes", allow: ["changes.post"] };
  expect(canRunNow(post, "global", layer)).toBe(true);
  on.post = false;
  expect(canRunNow(post, "global", layer)).toBe(false);
  on.post = true;
  on.comment = false;
  expect(canRunNow(post, "global", layer)).toBe(false); // the status menu is open: no post
  on.comment = true;
});

test("an action key does not run below an open change screen", () => {
  const layer: Layer = { id: "changes", allow: ["changes.post"] };
  const list = changeActions(controls);
  for (const id of ["changes.status", "changes.assignee", "changes.labels", "changes.comment", "changes.list", "changes.cancel", "changes.check", "changes.close", "changes.dismiss"]) {
    expect(canRunNow(list.find((a) => a.id === id)!, "list", layer)).toBe(false);
  }
});

test("the status, assignee, label, parent and comment actions need a target issue, and the list of open changes needs none", () => {
  const list = new Map(changeActions(controls).map((a) => [a.id, a]));
  on.target = false;
  for (const id of ["changes.status", "changes.assignee", "changes.labels", "changes.parent", "changes.comment"]) expect(canRunNow(list.get(id)!, "list", null)).toBe(false);
  expect(canRunNow(list.get("changes.list")!, "global", null)).toBe(true);
  on.target = true;
  for (const id of ["changes.status", "changes.assignee", "changes.labels", "changes.parent", "changes.comment"]) expect(canRunNow(list.get(id)!, "details", null)).toBe(true);
});

test("cancel, check again, close without checking and dismiss have no key, work in every issue context, and follow Rust's flags", () => {
  const list = new Map(changeActions(controls).map((a) => [a.id, a]));
  for (const [id, flag] of [["changes.cancel", "cancel"], ["changes.check", "check"], ["changes.close", "close"], ["changes.dismiss", "dismiss"]] as const) {
    const action = list.get(id)!;
    expect(action.keys).toEqual([]);
    expect(canRunNow(action, "relations", null)).toBe(true);
    on[flag] = false;
    expect(canRunNow(action, "relations", null)).toBe(false);
    on[flag] = true;
  }
});

test("every action runs its control, and no label says Retry", () => {
  calls.length = 0;
  for (const action of changeActions(controls)) {
    action.run();
    expect(action.label).not.toMatch(/retry/i);
  }
  expect(calls).toEqual(["status", "assignee", "labels", "parent", "comment", "list", "post", "escape", "cancel", "check", "close", "dismiss"]);
});

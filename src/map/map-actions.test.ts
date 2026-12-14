// The relation map's actions in the one action list (story 10.1), as plain data: the whole list passes the checks, the
// keys are the ones of docs/map.md, and of the change screens' letters only a, p and c work in the `map` context.

import { expect, test } from "nsh/test";

import { appActions } from "../app-actions";
import { boardActions, type BoardControls } from "../boards/board-actions";
import { changeActions, type ChangeControls } from "../changes/changes-actions";
import { findActions, type FindControls } from "../find/find-actions";
import { issueActions, type IssueControls } from "../issues/issue-actions";
import { relationsActions, type RelationsControls } from "../issues/relations-actions";
import { checkActions } from "../shortcuts/check";
import { timelineActions } from "../timeline/timeline-actions";
import { mapActions, type MapControls } from "./map-actions";

/** Controls that are always on. The checks never call them. */
const any = <T,>() => new Proxy({}, { get: () => () => true }) as T;
const layout = { toggleSidebar() {}, toggleDetails() {}, movePane() {}, canResize: () => true, resize() {}, resetSidebar() {} };
const setup = { isChecking: () => false, start() {} };
const everything = () => [
  ...appActions(layout, setup),
  ...issueActions(any<IssueControls>()),
  ...boardActions(any<BoardControls>()),
  ...relationsActions(any<RelationsControls>()),
  ...timelineActions(any()),
  ...findActions(any<FindControls>()),
  ...changeActions(any<ChangeControls>()),
  ...mapActions(any<MapControls>()),
];

test("relation map: the whole action list passes every check with the map's actions in it", () => {
  expect(checkActions(everything())).toEqual([]);
});

test("relation map: the map's keys are the ones of docs/map.md, and Cmd+5 and g m go to it", () => {
  const list = new Map(everything().map((a) => [a.id, a]));
  const keys = (id: string) => list.get(id)?.keys;
  expect(keys("view.map")).toEqual(["mod+5", "g m"]);
  expect(list.get("view.map")?.contexts).toEqual(["global"]);
  expect(keys("map.pan.left")).toEqual(["left", "h"]);
  expect(keys("map.pan.down")).toEqual(["down", "j"]);
  expect(keys("map.zoom.in")).toEqual(["plus"]);
  expect(keys("map.zoom.out")).toEqual(["minus"]);
  expect(keys("map.fit")).toEqual(["0"]);
  expect(keys("map.scope")).toEqual(["s"]);
  expect(keys("map.lane")).toEqual(["space"]);
  expect(keys("map.hierarchy")).toEqual(["shift+p"]);
  expect(keys("map.next")).toEqual(["."]);
  expect(keys("map.edge.next")).toEqual(["]"]);
  expect(keys("map.strip.next")).toEqual(["n"]);
  expect(list.get("map.pan.left")?.repeat).toBe(true);
  // Enter, f, o and y of the list also work on the map, and so do a, p and c of the change screens. s and l are the map's own.
  for (const id of ["details.open", "list.filter", "issue.openInJira", "issue.copyKey", "changes.assignee", "changes.parent", "changes.comment"]) expect(list.get(id)?.contexts).toContain("map");
  for (const id of ["changes.status", "changes.labels"]) expect(list.get(id)?.contexts).not.toContain("map");
});

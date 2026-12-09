// The two actions that open the palette and the help, and the layers they open. NONE OF THESE TESTS
// HAVE BEEN RUN. They are the app's list with the list's actions, so the key check covers the two
// new keys together with the old ones.

import { expect, test } from "nsh/test";

import { appActions } from "../app-actions";
import { issueActions, type IssueControls } from "../issues/issue-actions";
import { checkActions } from "../shortcuts/check";
import { layerFor } from "./layers";
import { HELP_ACTION_ID, PALETTE_ACTION_ID, paletteActions } from "./palette-actions";

const calls: string[] = [];
const controls = {
  togglePalette: () => calls.push("palette"),
  toggleHelp: () => calls.push("help"),
};
const issues: IssueControls = {
  move: () => {},
  toggle: () => {},
  right: () => {},
  left: () => {},
  openAll: () => {},
  closeAll: () => {},
  setLayout: () => {},
  toggleLayout: () => {},
  goTo: () => {},
  showList: () => {},
  showGantt: () => {},
  reload: () => {},
  syncNow: () => {},
  openInJira: () => {},
  copyKey: () => {},
  copyLink: () => {},
  openPull: () => {},
  sortBy: () => {},
  reverseSort: () => {},
  openFilter: () => {},
  openDisplay: () => {},
  setGroup: () => {},
  toggleField: () => {},
  canDisplay: () => true,
  clearFilters: () => {},
  hasFilters: () => true,
  openDetails: () => {},
  closeDetails: () => {},
  canRefresh: () => true,
  hasIssue: () => true,
  hasTarget: () => true,
  canToggle: () => true,
  canSync: () => true,
};
const layout = { toggleSidebar() {}, toggleDetails() {}, movePane() {}, canResize: () => true, resize() {}, resetSidebar() {} };

test("the two actions are global, in the View group, with Cmd+K and ? and the label of the action list", () => {
  const actions = paletteActions(controls);
  expect(actions.map((action) => action.id)).toEqual([PALETTE_ACTION_ID, HELP_ACTION_ID]);
  const [palette, help] = actions;
  expect(palette.label).toBe("Open command palette");
  expect(palette.keys).toEqual(["mod+k"]);
  expect(palette.contexts).toEqual(["global"]);
  expect(palette.group).toBe("View");
  // docs/shortcuts.md writes `?` as `shift+/`: `Kbd` shows it as `?`.
  expect(help.label).toBe("Show keyboard shortcuts");
  expect(help.keys).toEqual(["shift+/"]);
  expect(help.contexts).toEqual(["global"]);
  expect(help.group).toBe("View");
});

test("each action opens its own layer and closes it again", () => {
  calls.length = 0;
  const [palette, help] = paletteActions(controls);
  palette.run();
  help.run();
  expect(calls).toEqual(["palette", "help"]);
});

test("each layer allows only its own action, so its key closes it and nothing else runs", () => {
  expect(layerFor("palette")).toEqual({ id: "palette", allow: [PALETTE_ACTION_ID] });
  expect(layerFor("help")).toEqual({ id: "help", allow: [HELP_ACTION_ID] });
  expect(layerFor("palette").id).not.toBe(layerFor("help").id);
});

test("the app's list with the two actions passes every check: no duplicate IDs, valid keys, no conflicts", () => {
  expect(checkActions([...appActions(layout, undefined), ...paletteActions(controls), ...issueActions(issues)])).toEqual([]);
});

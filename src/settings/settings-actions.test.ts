// The Settings actions in the one action list. NONE OF THESE TESTS HAS BEEN RUN.
import { expect, test } from "nsh/test";

import { appActions } from "../app-actions";
import { issueActions, type IssueControls } from "../issues/issue-actions";
import { checkActions } from "../shortcuts/check";
import { settingsActions, SETTINGS_CLOSED_ID, SETTINGS_OPEN_ID } from "./settings-actions";
import type { Settings } from "./settings-state";

const calls: string[] = [];
const on = { open: true, edit: true, save: true, checkToken: true, saveToken: true, confirm: true, discarding: true, plan: false, real: true, tab: "changes" };
const fake = {
  open: () => on.open,
  tab: () => on.tab,
  canSwitch: () => true,
  go: () => {},
  busy: () => null,
  plan: () => (on.plan ? {} : null),
  discarding: () => (on.discarding ? () => {} : null),
  canEdit: () => on.edit,
  canSave: () => on.save,
  canCheckToken: () => on.checkToken,
  canSaveToken: () => on.saveToken,
  canConfirmDisconnect: () => on.confirm,
  show: (at: string | null) => calls.push(`show:${at}`),
  back: () => calls.push("back"),
  discard: () => calls.push("discard"),
  loadChoices: () => calls.push("loadChoices"),
  check: () => calls.push("check"),
  save: () => calls.push("save"),
  checkToken: () => calls.push("checkToken"),
  saveToken: () => calls.push("saveToken"),
  showPlan: () => calls.push("showPlan"),
  confirmDisconnect: () => calls.push("confirm"),
  real: {
    canReview: () => on.real,
    canAllow: () => on.real,
    canOff: () => on.real,
    canEdit: () => on.real,
    editing: () => on.real,
    busy: () => false,
    edit: () => calls.push("realEdit"),
    cancel: () => calls.push("realCancel"),
    review: () => calls.push("realReview"),
    allow: () => calls.push("realAllow"),
    off: () => calls.push("realOff"),
  },
} as unknown as Settings;

const actions = settingsActions(fake, { leaveTo: () => calls.push("leave") });
const find = (id: string) => {
  const action = actions.find((each) => each.id === id);
  if (action === undefined) throw new Error(`no action ${id}`);
  return action;
};

test("the Settings actions pass the checks of the one action list with the other actions", () => {
  const controls = new Proxy({}, { get: () => () => true }) as unknown as IssueControls;
  const layout = { toggleSidebar() {}, toggleDetails() {}, movePane() {}, canResize: () => true, resize() {}, resetSidebar() {} };
  expect(checkActions([...appActions(layout), ...issueActions(controls), ...actions])).toEqual([]);
});

test("Settings opens from every view with Cmd+, and from the palette, and the notice's action opens the period", () => {
  expect(find(SETTINGS_OPEN_ID).keys).toEqual(["mod+,"]);
  expect(find(SETTINGS_OPEN_ID).contexts).toEqual(["global"]);
  find(SETTINGS_OPEN_ID).run();
  find(SETTINGS_CLOSED_ID).run();
  expect(calls.slice(-2)).toEqual(["show:null", "show:closed"]);
  expect(find(SETTINGS_CLOSED_ID).contexts).toEqual(["global"]);
});

test("every action of the view works only in the Settings context and has a label that starts with a verb", () => {
  for (const action of actions.filter((each) => each.id !== SETTINGS_OPEN_ID && each.id !== SETTINGS_CLOSED_ID)) {
    expect(action.contexts).toEqual(["settings"]);
    expect(action.label).toMatch(/^[A-Z][a-z]+ /);
  }
});

test("typing never runs an action: no key is a plain character", () => {
  for (const action of actions) for (const key of action.keys) expect(key === "escape" || key.startsWith("mod+")).toBe(true);
});

test("each action runs its call, and is disabled when its state says so", () => {
  const pairs: [string, string][] = [
    ["settings.back", "back"],
    ["settings.loadChoices", "loadChoices"],
    ["settings.check", "check"],
    ["settings.save", "save"],
    ["settings.checkToken", "checkToken"],
    ["settings.saveToken", "saveToken"],
    ["settings.disconnect", "showPlan"],
    ["settings.discard", "discard"],
    ["settings.realEdit", "realEdit"],
    ["settings.realCancel", "realCancel"],
    ["settings.realReview", "realReview"],
    ["settings.realAllow", "realAllow"],
    ["settings.realOff", "realOff"],
  ];
  for (const [id, call] of pairs) {
    calls.length = 0;
    find(id).run();
    expect(calls).toEqual([call]);
  }
  // A yes is only for what shows: on another tab there is none.
  on.tab = "sync";
  for (const id of ["settings.realReview", "settings.realAllow"]) expect(find(id).enabled?.()).toBe(false);
  expect(find("settings.realOff").enabled?.()).toBe(true);
  on.tab = "changes";
  on.save = false;
  on.confirm = false;
  on.discarding = false;
  on.real = false;
  for (const id of ["settings.realEdit", "settings.realCancel", "settings.realReview", "settings.realAllow", "settings.realOff"]) expect(find(id).enabled?.()).toBe(false);
  expect(find("settings.save").enabled?.()).toBe(false);
  expect(find("settings.confirmDisconnect").enabled?.()).toBe(false);
  expect(find("settings.discard").enabled?.()).toBe(false);
  expect(find("settings.keepEditing").enabled?.()).toBe(false);
  on.open = false;
  expect(find("settings.back").enabled?.()).toBe(false);
});

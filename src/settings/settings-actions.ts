// The Settings actions for the one action list (story 6.3). No NSH calls: the state gives the functions, so a test
// can check the list with stand-ins. Every action works from the keyboard, the mouse (a button runs it by
// its ID) and the palette. Typing letters in a field never runs one: the keys have `mod` or are Esc.
// "Check the settings" runs on Cmd+Enter while a field has the focus (`when: "always"`).

import type { Action } from "../shortcuts/action";
import { TABS, type Settings, type Tab } from "./settings-state";

/** The action that opens Settings (Cmd+,), from every view. */
export const SETTINGS_OPEN_ID = "settings.open";
/** The action that opens Settings at "how long closed issues are kept" (the timeline's notice runs it). */
export const SETTINGS_CLOSED_ID = "settings.closedIssues";

/** The action that shows a tab. */
export const tabAction = (tab: Tab) => `settings.tab.${tab}`;

/** What Settings needs from the window: where "back" goes. */
export interface SettingsHost {
  /** Leaves for the Issues view (or the view that was before). */
  leaveTo: () => void;
}

/** The actions. The view's own work only in the `settings` context (the main area while the view shows). */
export function settingsActions(settings: Settings, host: SettingsHost): Action[] {
  const inView = ["settings"] as const;
  return [
    {
      id: SETTINGS_OPEN_ID,
      label: "Open Settings",
      group: "Settings",
      keys: ["mod+,"],
      contexts: ["global"],
      run: () => settings.show(null),
    },
    {
      id: SETTINGS_CLOSED_ID,
      label: "Change how long closed issues are kept",
      group: "Settings",
      keys: [],
      contexts: ["global"],
      run: () => settings.show("closed"),
    },
    {
      id: "settings.back",
      label: "Leave Settings",
      group: "Settings",
      keys: ["escape"],
      contexts: inView,
      // A field of Settings can have the focus (the period field, from the timeline notice): Esc still leaves.
      when: "always",
      enabled: () => settings.open(),
      run: () => settings.back(host.leaveTo),
    },
    ...TABS.map(
      (tab): Action => ({
        id: tabAction(tab.id),
        label: `Show the ${tab.title} settings`,
        group: "Settings",
        keys: [],
        contexts: inView,
        enabled: () => settings.open() && settings.canSwitch(),
        run: () => settings.go(tab.id),
      }),
    ),
    {
      id: "settings.loadChoices",
      label: "Load the projects and fields from Jira",
      group: "Settings",
      keys: [],
      contexts: inView,
      enabled: () => settings.open() && settings.canEdit(),
      run: () => void settings.loadChoices(),
    },
    {
      id: "settings.check",
      label: "Check the settings with Jira",
      group: "Settings",
      keys: ["mod+enter"],
      contexts: inView,
      // The key is pressed while a settings field has the focus. The field uses it, so the
      // binding needs `when: "always"` to fire while typing (as the comment editor's Post does).
      when: "always",
      enabled: () => settings.open() && settings.canEdit(),
      run: () => void settings.check(),
    },
    {
      id: "settings.save",
      label: "Save the settings",
      group: "Settings",
      keys: ["mod+s"],
      contexts: inView,
      enabled: () => settings.open() && settings.canSave(),
      run: () => void settings.save(),
    },
    {
      id: "settings.checkToken",
      label: "Check the new token",
      group: "Settings",
      keys: [],
      contexts: inView,
      enabled: () => settings.open() && settings.canCheckToken(),
      run: () => void settings.checkToken(),
    },
    {
      id: "settings.saveToken",
      label: "Save the new token",
      group: "Settings",
      keys: [],
      contexts: inView,
      enabled: () => settings.open() && settings.canSaveToken(),
      run: () => void settings.saveToken(),
    },
    {
      id: "settings.realEdit",
      label: "Change what is allowed on this Jira site",
      group: "Settings",
      keys: [],
      contexts: inView,
      enabled: () => settings.open() && settings.canSwitch() && settings.real.canEdit(),
      run: () => {
        settings.go("changes");
        settings.real.edit();
      },
    },
    {
      id: "settings.realCancel",
      label: "Keep what is allowed on this Jira site",
      group: "Settings",
      keys: [],
      contexts: inView,
      enabled: () => settings.open() && settings.real.editing() && !settings.real.busy(),
      run: () => void settings.real.cancel(),
    },
    {
      id: "settings.realReview",
      label: "Review the changes to allow on this Jira site",
      group: "Settings",
      keys: [],
      contexts: inView,
      enabled: () => settings.open() && settings.tab() === "changes" && settings.real.canReview(),
      run: () => settings.real.review(),
    },
    {
      id: "settings.realAllow",
      label: "Allow the reviewed changes on this Jira site",
      group: "Settings",
      keys: [],
      contexts: inView,
      enabled: () => settings.open() && settings.tab() === "changes" && settings.real.canAllow(),
      run: () => settings.real.allow(),
    },
    {
      id: "settings.realOff",
      label: "Turn off changes on this Jira site",
      group: "Settings",
      keys: [],
      contexts: inView,
      enabled: () => settings.open() && settings.real.canOff(),
      run: () => {
        settings.go("changes"); // the result shows there
        settings.real.off();
      },
    },
    {
      id: "settings.disconnect",
      label: "Disconnect from Jira",
      group: "Settings",
      keys: [],
      contexts: inView,
      enabled: () => settings.open() && settings.busy() === null && settings.plan() === null,
      run: () => void settings.showPlan(),
    },
    {
      id: "settings.confirmDisconnect",
      label: "Confirm the disconnect and remove the saved issues",
      group: "Settings",
      keys: [],
      contexts: inView,
      enabled: () => settings.open() && settings.canConfirmDisconnect(),
      run: () => void settings.confirmDisconnect(),
    },
    {
      id: "settings.keepEditing",
      label: "Keep editing the settings",
      group: "Settings",
      keys: [],
      contexts: inView,
      enabled: () => settings.open() && settings.discarding() !== null,
      run: () => settings.back(host.leaveTo),
    },
    {
      id: "settings.discard",
      label: "Discard the changes and leave Settings",
      group: "Settings",
      keys: [],
      contexts: inView,
      enabled: () => settings.open() && settings.discarding() !== null,
      run: () => settings.discard(),
    },
  ];
}

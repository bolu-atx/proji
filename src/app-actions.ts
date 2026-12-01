// The app's action list: every action that works today. Each feature adds its actions here.
// The shortcut code (`src/shortcuts/`) binds the keys. Only that folder binds keys.

import { followSystemColorScheme, toggleColorScheme } from "./color-scheme-state";
import type { Action } from "./shortcuts/action";
import { toggleHintBar } from "./hint-bar-state";
import { layoutActions, type LayoutControls } from "./layout/layout-actions";
import { setupActions, type SetupControls } from "./setup/setup-actions";

/** Shows or hides the hint bar. */
export const HINT_BAR_ACTION: Action = {
  id: "hintBar.toggle",
  label: "Show or hide the hint bar",
  group: "View",
  keys: ["mod+/"],
  contexts: ["global"],
  run: toggleHintBar,
};

/** Light and dark: the button in the title bar, and the way back to the Mac's setting. */
export const COLOR_SCHEME_ACTIONS: readonly Action[] = [
  {
    id: "colorScheme.toggle",
    label: "Switch between light and dark",
    group: "View",
    keys: [],
    contexts: ["global"],
    run: toggleColorScheme,
  },
  {
    id: "colorScheme.system",
    label: "Use the light or dark setting of this Mac",
    group: "View",
    keys: [],
    contexts: ["global"],
    run: followSystemColorScheme,
  },
];

/** Every action of the app. The layout and the setup check give their controls: the state that their
 * actions change. A window without a setup check (the layout test app) leaves `setup` out. */
export function appActions(layout: LayoutControls, setup?: SetupControls): readonly Action[] {
  return [HINT_BAR_ACTION, ...COLOR_SCHEME_ACTIONS, ...layoutActions(layout), ...(setup === undefined ? [] : setupActions(setup))];
}

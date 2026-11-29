// The app's action list: every action that works today. Each feature adds its actions here.
// The shortcut code (`src/shortcuts/`) binds the keys. Only that folder binds keys.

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

/** Every action of the app. The layout and the setup check give their controls: the state that their
 * actions change. A window without a setup check (the layout test app) leaves `setup` out. */
export function appActions(layout: LayoutControls, setup?: SetupControls): readonly Action[] {
  return [HINT_BAR_ACTION, ...layoutActions(layout), ...(setup === undefined ? [] : setupActions(setup))];
}

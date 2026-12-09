// The layout's actions for the one action list. No NSH calls: the layout state gives the
// functions, so a test can check the list with stand-ins.

import type { Action } from "../shortcuts/action";

/** What the layout's actions do. `layout-state.ts` makes the real ones. */
export interface LayoutControls {
  toggleSidebar(): void;
  toggleDetails(): void;
  /** Moves the focus to the next (1) or previous (-1) visible pane. */
  movePane(step: 1 | -1): void;
  /** Whether the focused pane can change width. */
  canResize(): boolean;
  /** Widens (1) or narrows (-1) the focused pane by one step. */
  resize(direction: 1 | -1): void;
  /** Puts the sidebar back to its first width. */
  resetSidebar(): void;
}

/** The layout's actions. They are global: they work from every pane, even while typing (they
 * have `mod`, `alt` or an F key). */
export function layoutActions(layout: LayoutControls): Action[] {
  return [
    {
      id: "sidebar.toggle",
      label: "Show or hide the sidebar",
      group: "View",
      keys: ["mod+\\"],
      contexts: ["global"],
      run: () => layout.toggleSidebar(),
    },
    {
      id: "details.toggle",
      label: "Show or hide the details pane",
      group: "View",
      keys: ["mod+shift+\\"],
      contexts: ["global"],
      // The bar keeps its five places for the pane's own actions; the key shows in the palette and the help.
      noHint: true,
      run: () => layout.toggleDetails(),
    },
    {
      id: "pane.next",
      label: "Go to the next pane",
      group: "View",
      keys: ["f6"],
      contexts: ["global"],
      run: () => layout.movePane(1),
    },
    {
      id: "pane.previous",
      label: "Go to the previous pane",
      group: "View",
      keys: ["shift+f6"],
      contexts: ["global"],
      run: () => layout.movePane(-1),
    },
    {
      id: "pane.wider",
      label: "Make the pane wider",
      group: "View",
      keys: ["mod+alt+right"],
      contexts: ["global"],
      enabled: () => layout.canResize(),
      run: () => layout.resize(1),
    },
    {
      id: "pane.narrower",
      label: "Make the pane narrower",
      group: "View",
      keys: ["mod+alt+left"],
      contexts: ["global"],
      enabled: () => layout.canResize(),
      run: () => layout.resize(-1),
    },
    {
      id: "sidebar.resetWidth",
      label: "Reset the sidebar width",
      group: "View",
      keys: [],
      contexts: ["global"],
      run: () => layout.resetSidebar(),
    },
  ];
}

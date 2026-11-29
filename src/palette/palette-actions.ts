// The two actions that open the command palette and the shortcut help. They are part of the one
// action list: `src/layout/app-layout.tsx` adds them, so their labels, keys, hint and palette rows
// all come from there. A window that is not an `AppLayout` (onboarding) does not get them.

import type { Action } from "../shortcuts/action";

/** The action that opens the command palette. It is left out of the palette's own rows. */
export const PALETTE_ACTION_ID = "palette.open";
/** The action that opens the shortcut help. The hint bar's `?` runs it too. */
export const HELP_ACTION_ID = "help.open";

/** What the two actions do. `layers.ts` makes the real ones. */
export interface PaletteControls {
  /** Opens the palette, or closes it when it is the open layer. */
  togglePalette(): void;
  /** Opens the help, or closes it when it is the open layer. */
  toggleHelp(): void;
}

/** The two global actions. `?` is written `shift+/`, as the rest of the list writes keys. */
export function paletteActions(controls: PaletteControls): Action[] {
  return [
    {
      id: PALETTE_ACTION_ID,
      label: "Open command palette",
      group: "View",
      keys: ["mod+k"],
      contexts: ["global"],
      run: () => controls.togglePalette(),
    },
    {
      id: HELP_ACTION_ID,
      label: "Show keyboard shortcuts",
      group: "View",
      keys: ["shift+/"],
      contexts: ["global"],
      run: () => controls.toggleHelp(),
    },
  ];
}

// The layers above the panes: the command palette and the shortcut help. Only one is open. A layer
// goes to `bindShortcuts`, which then removes the pane and global keys, so only the actions the
// layer allows still run from the keyboard (docs/shortcuts.md, "Sequences"). The palette is in the
// story's "Decided" list, point 2: its own action stays allowed, so `Cmd+K` closes it.

import { signal } from "nsh";

import type { Context, Layer } from "../shortcuts/action";
import { FIND_ACTION_ID } from "../find/find-actions";
import { HELP_ACTION_ID, PALETTE_ACTION_ID, type PaletteControls } from "./palette-actions";

/** The layers that the app layout can open. */
export type LayerId = "palette" | "help" | "find";

/** The layer of each id, with the one action that still runs while it is open. `?` closes the help
 * only when its search field does not have the focus: a text key does not run while a field edits
 * (docs/shortcuts.md, "Which action runs", rule 3). */
export function layerFor(id: LayerId): Layer {
  if (id === "find") return { id: "find", allow: [FIND_ACTION_ID] }; // `Cmd+F` closes it; its own keys are `dialog` actions
  return id === "palette" ? { id: "palette", allow: [PALETTE_ACTION_ID] } : { id: "help", allow: [HELP_ACTION_ID] };
}

/** What the app layout and the overlay need from the layer state. */
export interface Layers {
  /** Which layer is open, or `null`. */
  id: () => LayerId | null;
  /** The open layer, as `bindShortcuts` takes it. */
  layer: () => Layer | null;
  /** The action context of the pane that had the focus when the open layer opened. A row of the
   * palette runs there, not in the layer. */
  origin: () => Context;
  /** Opens that layer, or closes it when it is the open one. */
  toggle: (id: LayerId) => void;
  /** Closes the open layer. */
  close: () => void;
  /** What the two actions of the list do. */
  controls: PaletteControls;
}

/** Makes the layer state. `context` is the context of the focused pane, read when a layer opens. */
export function createLayers(context: () => Context): Layers {
  const open = signal<LayerId | null>(null);
  const origin = signal<Context>("global");

  // A layer takes the keyboard focus, not the layout's pane state: `focused` changes only as a
  // pane reports `onFocusIn`, so the saved context is still the pane that had the focus before the
  // first layer opened, also when the palette opens the help from itself.
  function show(id: LayerId) {
    if (open() === null) origin.set(context());
    open.set(id);
  }
  const layers: Layers = {
    id: open,
    layer: () => {
      const id = open();
      return id === null ? null : layerFor(id);
    },
    origin,
    toggle: (id) => (open() === id ? open.set(null) : show(id)),
    close: () => open.set(null),
    controls: {
      togglePalette: () => layers.toggle("palette"),
      toggleHelp: () => layers.toggle("help"),
    },
  };
  return layers;
}

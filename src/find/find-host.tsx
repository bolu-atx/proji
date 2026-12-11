// What the app layout needs to show the find window: its actions (they open the window through the layer
// state, which the layout owns) and the window itself. The layout adds both, so a window without a layout
// (onboarding) has neither.

import { Window } from "nsh/desktop";
import type { JSX } from "nsh/types";

import type { Layers } from "../palette/layers";
import type { Action } from "../shortcuts/action";
import type { Shortcuts } from "../shortcuts/bind";
import { findActions } from "./find-actions";
import type { Find } from "./find-state";
import { FindWindow } from "./find-window";

/** The find window, for `AppLayout`'s `find` prop. */
export interface FindHost {
  actions(layers: Layers): Action[];
  overlay(layers: Layers, shortcuts: Shortcuts): JSX.Element;
}

/** Makes the host of a find state. */
export function findHost(find: Find): FindHost {
  return {
    actions: (layers) => findActions({ ...find.controls, toggle: () => layers.toggle("find"), bringForward: () => Window.get("main")?.focus() }),
    overlay: (layers, shortcuts) => <FindWindow find={find} layers={layers} shortcuts={shortcuts} />,
  };
}

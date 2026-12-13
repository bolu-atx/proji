// The state of the map's layout dialog (story 10.2). Rust owns the values, their steps, ranges, defaults and words, the
// saved text and the new layout (`RelationMap.layoutSettings`, `loadLayout`, `tune`). This file keeps whether the dialog
// is open, the rows that Rust gave last, and the latest saved text, which it saves in `map.layout` and gives to the
// relation map of each new session.

import { batch, computed, signal, untracked } from "nsh";
import type { MapParam, MapTuning, RelationMap } from "jira";

import type { Layer } from "../shortcuts/action";
import { saveMapLayout } from "./map-choices";

/** The members of Rust's `RelationMap` that the dialog uses. */
export type TuningMapLike = Pick<RelationMap, "layoutSettings" | "loadLayout" | "tune">;

/** The layer that the open dialog makes: no key of the panes works below it. */
export const MAP_LAYOUT_LAYER: Layer = { id: "map-layout" };

/** Makes the dialog's state. `relationMap` is the session's map (or `null`), `request` prepares the map again (that
 * prepare settles it with the new values), and `focusMain` gives the focus back to the map. */
export function createMapLayout(options: { relationMap: () => TuningMapLike | null; request: () => void; focusMain: () => void }) {
  const open = signal(false);
  const tuning = signal<MapTuning | null>(null);
  /** The text that Storage holds: read at start, then Rust's text after each change. */
  let saved: string | null = null;

  function tune(param: MapParam | null, steps: number) {
    const map = options.relationMap();
    if (map === null) return;
    const next = map.tune({ param, steps });
    tuning.set(next);
    if (next.saved === saved) return;
    saved = next.saved;
    saveMapLayout(saved);
    options.request();
  }

  return {
    open: open as () => boolean,
    tuning: tuning as () => MapTuning | null,
    layer: computed<Layer | null>(() => (open() ? MAP_LAYOUT_LAYER : null)),
    /** The text read from Storage at start. */
    setSaved(text: string | null) {
      saved = text;
    },
    /** Gives the latest saved text to a session's map: Rust checks it. */
    attach(map: TuningMapLike) {
      map.loadLayout(saved);
    },
    controls: {
      /** Opens the dialog with Rust's rows. */
      openLayout() {
        const map = options.relationMap();
        if (map === null) return;
        batch(() => {
          tuning.set(map.layoutSettings());
          open.set(true);
        });
      },
      closeLayout() {
        if (!untracked(open)) return;
        open.set(false);
        options.focusMain();
      },
      /** One step of a value: 1 up, -1 down. The growth direction goes round. */
      step: (param: MapParam, steps: 1 | -1) => tune(param, steps),
      /** Every value back to its default. */
      reset: () => tune(null, 0),
    },
  };
}

/** The state of the layout dialog. */
export type MapLayout = ReturnType<typeof createMapLayout>;

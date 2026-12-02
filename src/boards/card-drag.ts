// Dragging a Sprint card to another lane (story 8.4, #34). It is only a way to OPEN the "Move to column…"
// flow with that column chosen: the drop sends nothing. Rust's list of allowed changes and the person's
// choice still decide, exactly as with `m`, the mouse menu and the palette.
//
// The card becomes the responder only after the pointer moves a few points, so a plain press still
// selects it. At the start, each lane is measured once (`measure()`: page coordinates, the same as the
// pointer's `pageX`); the lane under the pointer is found from those frames. A drop outside every lane,
// on the card's own lane or after a cancel does nothing.

import { batch, signal, untracked } from "nsh";
import type { ViewRef } from "nsh/types";

/** How far the pointer moves before a press becomes a drag, in points. */
export const DRAG_START = 6;

interface Frame {
  lane: number;
  left: number;
  right: number;
  top: number;
  bottom: number;
}

export function createCardDrag(options: {
  /** The lane a card is in now, or `null`. */
  laneOf: (id: string) => number | null;
  /** The card was dropped on another lane. */
  drop: (id: string, lane: number) => void;
}) {
  const dragging = signal<{ id: string; x: number; y: number } | null>(null);
  const over = signal<number | null>(null);
  const views = new Map<number, ViewRef>();
  let frames: Frame[] = [];
  let run = 0; // a late measure of an ended drag is dropped

  const hit = (x: number, y: number): number | null =>
    frames.find((one) => x >= one.left && x < one.right && y >= one.top && y < one.bottom)?.lane ?? null;

  function end() {
    run++;
    frames = [];
    batch(() => {
      dragging.set(null);
      over.set(null);
    });
  }

  return {
    dragging: dragging as () => { id: string; x: number; y: number } | null,
    over: over as () => number | null,
    /** Each lane gives its view, to be measured at the start of a drag. `undefined` removes it. */
    register(lane: number, view: ViewRef | undefined) {
      if (view === undefined) views.delete(lane);
      else views.set(lane, view);
    },
    async start(id: string, x: number, y: number) {
      const mine = ++run;
      dragging.set({ id, x, y });
      const measured = await Promise.all(
        [...views].map(async ([lane, view]) => {
          const got = await view.measure().catch(() => null);
          if (got === null) return null;
          const { pagePosition, bounds } = got;
          return { lane, left: pagePosition.x, right: pagePosition.x + bounds.size.width, top: pagePosition.y, bottom: pagePosition.y + bounds.size.height };
        }),
      );
      if (mine !== run) return;
      frames = measured.filter((one): one is Frame => one !== null);
      const now = untracked(dragging);
      if (now !== null) over.set(hit(now.x, now.y));
    },
    move(x: number, y: number) {
      const now = untracked(dragging);
      if (now === null) return;
      batch(() => {
        dragging.set({ id: now.id, x, y });
        over.set(hit(x, y));
      });
    },
    release(x: number, y: number) {
      const now = untracked(dragging);
      const lane = hit(x, y);
      end();
      if (now === null || lane === null || lane === options.laneOf(now.id)) return;
      options.drop(now.id, lane);
    },
    cancel: end,
  };
}

export type CardDrag = ReturnType<typeof createCardDrag>;

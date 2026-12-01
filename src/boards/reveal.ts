// Scrolls a `List` of items with KNOWN heights the shortest way that shows item `index` in full. The List says where its viewport
// starts (`measureScrollPosition`: an item and how far into it), and the heights are known, so the rest is arithmetic. It sends no
// command while the user scrolls (a command ends the platform's trackpad momentum, docs/nsh.md, story 1.2), and none when the
// item is already in view.

import type { ListRef } from "nsh";

import type { ScrollTrack } from "../issues/scroll-track";

/** Where the items of a list are. */
export interface Heights {
  /** The points above an item. */
  top(index: number): number;
  height(index: number): number;
}

/** Every item has one height. */
export const even = (height: number): Heights => ({ top: (index) => index * height, height: () => height });

/** Cards of one height, with lower headings at the places `headings` (in order). */
export function withHeadings(card: number, heading: number, headings: readonly number[]): Heights {
  return {
    top(index) {
      const above = headings.filter((at) => at < index).length;
      return (index - above) * card + above * heading;
    },
    height: (index) => (headings.includes(index) ? heading : card),
  };
}

/** How to scroll so that the items `first` to `index` show, or `null` if they do. `first` is the heading of the card at `index`, or
 * `index` itself. If both do not fit, the card comes first. */
export function target(heights: Heights, at: { index: number; offset: number }, viewport: number, index: number, first: number): { index: number; viewPosition: 0 | 1 } | null {
  const start = heights.top(at.index) + at.offset;
  const end = heights.top(index) + heights.height(index);
  const from = end - heights.top(first) <= viewport ? first : index;
  if (heights.top(from) < start) return { index: from, viewPosition: 0 };
  return end > start + viewport ? { index, viewPosition: 1 } : null;
}

/** Resolves when the items are in view, or when there was nothing to do. It never rejects. */
export async function revealItem(list: ListRef | undefined, track: ScrollTrack, index: number, heights: Heights, viewport: number, first = index): Promise<void> {
  if (list === undefined || viewport <= 0 || index < 0) return;
  try {
    if (track.userScrolling()) return;
    const at = await list.measureScrollPosition();
    if (at === null || track.userScrolling()) return;
    const to = target(heights, at, viewport, index, first);
    if (to !== null) track.ownCommand(() => list.scrollToIndex({ index: to.index, animated: false, viewPosition: to.viewPosition }));
  } catch {
    // The list went away: there is nothing to scroll.
  }
}

// Scrolls a `List` of items with ONE fixed height the shortest way that shows item `index` in full. The List says where its viewport
// starts (`measureScrollPosition`: an item and how far into it), and the heights are fixed, so the rest is arithmetic. It sends no
// command while the user scrolls (a command ends the platform's trackpad momentum, docs/nsh.md, story 1.2), and none when the
// item is already in view.

import type { ListRef } from "nsh";

import type { ScrollTrack } from "../issues/scroll-track";

/** Resolves when the item is in view, or when there was nothing to do. It never rejects. */
export async function revealItem(list: ListRef | undefined, track: ScrollTrack, index: number, height: number, viewport: number): Promise<void> {
  if (list === undefined || viewport <= 0 || index < 0) return;
  try {
    if (track.userScrolling()) return;
    const at = await list.measureScrollPosition();
    if (at === null || track.userScrolling()) return;
    const top = (index - at.index) * height - at.offset;
    if (top < 0) track.ownCommand(() => list.scrollToIndex({ index, animated: false, viewPosition: 0 }));
    else if (top + height > viewport) track.ownCommand(() => list.scrollToIndex({ index, animated: false, viewPosition: 1 }));
  } catch {
    // The list went away: there is nothing to scroll.
  }
}

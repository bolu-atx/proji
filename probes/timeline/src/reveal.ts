// Keeps the selected row in view. The list registers how it scrolls; the actions call `revealRow`
// after they change the selection or the open rows. A scroll command is sent only when the row is
// outside the visible range, so the list's own scrolling is left alone.

import { firstRow, indexById, visibleRows } from "./state";

type Scroller = (index: number) => void;
type Measure = () => void;

let scroller: Scroller | null = null;
let measure: Measure | null = null;

/** Tells which function scrolls the list. It returns a function that removes it. */
export function setScroller(next: Scroller): () => void {
  scroller = next;
  return () => {
    if (scroller === next) scroller = null;
  };
}

/** Tells which function measures where the list starts after rows changed. It returns a function
 * that removes it. */
export function setMeasure(next: Measure): () => void {
  measure = next;
  return () => {
    if (measure === next) measure = null;
  };
}

/** Asks the list where its viewport starts now. Opening or closing a row above the viewport moves
 * the rows below it, and the frame must start at the row the list really starts at. */
export function remeasure() {
  measure?.();
}

/** Scrolls the list to row `id` when it is not on screen. It does nothing when it is. */
export function revealRow(id: string | null) {
  if (id === null || scroller === null) return;
  const index = indexById().get(id);
  if (index === undefined) return;
  const first = firstRow();
  if (index < first || index >= first + visibleRows() - 2) scroller(index);
}

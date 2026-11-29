// Keeps the selected row in view. The view that shows registers how it scrolls. Actions call
// `reveal` after they change the selection, the open rows or the order.

/** Scrolls the shortest way that shows row `id`. The promise settles once the scroll has been
 * requested, or once the view knows that none is needed. It also settles when a newer request
 * replaces it, when the view cannot scroll yet, and when the view goes away. It never rejects. A view
 * that cannot tell when its scroll is done (the `Tree`: `revealItem` returns nothing) settles at once. */
type Scroller = (id: string) => Promise<void>;

let scroller: Scroller | null = null;

/** The requests that have not settled. Only the scripted run reads them. */
const pending = new Set<Promise<void>>();

/** Tells which function scrolls the view that shows now. It returns a function that removes it. */
export function setScroller(next: Scroller): () => void {
  scroller = next;
  return () => {
    if (scroller === next) scroller = null;
  };
}

let revealCalls = 0;
/** How many times `reveal` was called since the last reset. A test checks that a background update
 * never calls it. */
export function revealCount(reset = false): number {
  const count = revealCalls;
  if (reset) revealCalls = 0;
  return count;
}

/** Scrolls the shown view the shortest way that brings row `id` into view. Does nothing when it
 * is in view already. Actions do not wait for the result: normal use ignores it. */
export function reveal(id: string | null): Promise<void> {
  revealCalls++;
  if (id === null || scroller === null) return Promise.resolve();
  const request = scroller(id).catch(() => {});
  pending.add(request);
  void request.then(() => pending.delete(request));
  return request;
}

/** Settles once every request so far has settled, including the ones that came while it waited. */
export async function revealsSettled(): Promise<void> {
  while (pending.size > 0) await Promise.all([...pending]);
}

type OffsetScroller = (offset: number) => void;

let offsetScroller: OffsetScroller | null = null;

/** Tells which function scrolls the shown view to an offset in points. Only the `List` views have
 * one. The scripted scroll uses it. It returns a function that removes it. */
export function setOffsetScroller(next: OffsetScroller): () => void {
  offsetScroller = next;
  return () => {
    if (offsetScroller === next) offsetScroller = null;
  };
}

/** Scrolls the shown view to `offset` points from the top. Returns false when the view cannot. */
export function scrollToOffset(offset: number): boolean {
  if (offsetScroller === null) return false;
  offsetScroller(offset);
  return true;
}

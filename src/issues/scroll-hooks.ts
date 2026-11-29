// Two hooks between the state and the mounted list. The list registers how it keeps its first
// visible row in place and how it scrolls to a row. The state calls them. With no list mounted,
// an update just applies and a reveal does nothing.

/** Applies a change to the rows while keeping the first visible row where it is. `current` says
 * whether the change is still the newest one. */
export type Preserve = (apply: () => void, current: () => boolean) => Promise<void>;
/** Scrolls the shortest way that shows a row. */
export type Scroller = (id: string) => Promise<void>;

let preserver: Preserve | null = null;
let scroller: Scroller | null = null;

/** Registers the list's anchor. Gives back a function that removes it. */
export function registerAnchor(next: Preserve): () => void {
  preserver = next;
  return () => {
    if (preserver === next) preserver = null;
  };
}

/** Applies `apply` through the list's anchor. */
export async function preserveAnchor(apply: () => void, current: () => boolean) {
  if (preserver !== null) await preserver(apply, current);
  else if (current()) apply();
}

/** Registers the list's scroll to a row. Gives back a function that removes it. */
export function setScroller(next: Scroller): () => void {
  scroller = next;
  return () => {
    if (scroller === next) scroller = null;
  };
}

/** Scrolls the shown list the shortest way that brings row `id` into view. It never rejects. */
export function reveal(id: string | null): Promise<void> {
  if (id === null || scroller === null) return Promise.resolve();
  return scroller(id).catch(() => {});
}

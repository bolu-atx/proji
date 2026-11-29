// Two hooks between a view's state and its mounted list. The list registers how it keeps its first
// visible row in place and how it scrolls to a row. The state calls them. With no list mounted,
// an update just applies and a reveal does nothing. Each view makes its own hooks (`createScrollHooks`):
// two views never call each other's list.

/** Applies a change to the rows while keeping the first visible row where it is. `current` says
 * whether the change is still the newest one. */
export type Preserve = (apply: () => void, current: () => boolean) => Promise<void>;
/** Scrolls the shortest way that shows a row. */
export type Scroller = (id: string) => Promise<void>;

/** The hooks of one view. */
export function createScrollHooks() {
  let preserver: Preserve | null = null;
  let scroller: Scroller | null = null;
  return {
    /** Registers the list's anchor. Gives back a function that removes it. */
    registerAnchor(next: Preserve): () => void {
      preserver = next;
      return () => {
        if (preserver === next) preserver = null;
      };
    },
    /** Applies `apply` through the list's anchor. */
    async preserveAnchor(apply: () => void, current: () => boolean) {
      if (preserver !== null) await preserver(apply, current);
      else if (current()) apply();
    },
    /** Registers the list's scroll to a row. Gives back a function that removes it. */
    setScroller(next: Scroller): () => void {
      scroller = next;
      return () => {
        if (scroller === next) scroller = null;
      };
    },
    /** Scrolls the shown list the shortest way that brings row `id` into view. It never rejects. */
    reveal(id: string | null): Promise<void> {
      if (id === null || scroller === null) return Promise.resolve();
      return scroller(id).catch(() => {});
    },
  };
}

/** The hooks of one view. */
export type ScrollHooks = ReturnType<typeof createScrollHooks>;

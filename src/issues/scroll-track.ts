// Tells the user's scrolling from the app's own. Pattern of story 1.2 (probes/list/src/anchor.ts):
// the List's `onScroll` has no cause, so the app opens an "own" window while it changes rows or
// sends a scroll command, and keeps the offsets reported meanwhile apart. A scroll command ends the
// platform's trackpad momentum (docs/nsh.md, story 1.2), so the app must never send one while the
// user scrolls.
//
// A trackpad sends drag start and end, then momentum start and end. A mouse wheel sends only
// `onScroll`, then a scroll end when it rests. A wheel that sent no scroll end counts as scrolling
// for `WHEEL_LIMIT` ms at most.
//
// Each list makes its own tracker (`createScrollTrack`), so two views never see each other's scrolling.
const WHEEL_LIMIT = 1000;
/** Resolves a frame after now. */
export function afterFrame(): Promise<void> {
  return new Promise<void>((resolve) => requestAnimationFrame(() => resolve()));
}

/** The tracker of one list: its own scrolling state and the functions that read it. */
export function createScrollTrack() {
  let dragging = false;
  let momentum = false;
  let wheel = false;
  let seq = 0;
  let lastAt = -Infinity;
  let lastY = 0;
  let ownDepth = 0;
  let ownOffsets: number[] = [];

  /** Opens (true) or closes (false) a window in which scroll events are the app's own. */
  function ownScroll(on: boolean) {
    ownDepth = Math.max(0, ownDepth + (on ? 1 : -1));
    if (ownDepth === 0) ownOffsets = [];
  }

  /** Runs an app scroll command. Its scroll events, up to a frame later, are not the user's. */
  function ownCommand(run: () => void) {
    ownScroll(true);
    try {
      run();
    } finally {
      void afterFrame().then(() => ownScroll(false));
    }
  }

  /** The offset the List last reported. */
  function scrollOffset(): number {
    return lastY;
  }

  /** The offsets reported in an own window since the last call. */
  function takeOwnOffsets(): number[] {
    const out = ownOffsets;
    ownOffsets = [];
    return out;
  }

  /** An update could not explain a movement: it was the user's. */
  function claimUserScroll() {
    seq++;
    wheel = true;
    lastAt = performance.now();
  }

  /** How many scroll events the user's input has made so far. */
  function userScrollCount(): number {
    return seq;
  }

  /** Whether the user is scrolling now: a drag, momentum, or a wheel that has not rested. */
  function userScrolling(): boolean {
    return dragging || momentum || (wheel && performance.now() - lastAt < WHEEL_LIMIT);
  }

  /** The List's handlers that tell what the user does. */
  const userScroll = {
    onScroll(e: { offset: { y: number } }) {
      if (e.offset.y === lastY) return; // a report without a new offset is layout, not scrolling
      lastY = e.offset.y;
      if (ownDepth > 0) {
        if (ownOffsets.length < 1000) ownOffsets.push(e.offset.y);
        return;
      }
      claimUserScroll();
    },
    onScrollDragStart() {
      dragging = true;
    },
    onScrollDragEnd() {
      dragging = false;
    },
    onMomentumStart() {
      momentum = true;
    },
    onMomentumEnd() {
      momentum = false;
    },
    onScrollEnd() {
      dragging = false;
      momentum = false;
      wheel = false;
    },
  };

  /** Forgets the user's scrolling. A new list starts with none, whatever the old one did. */
  function resetUserScroll() {
    dragging = false;
    momentum = false;
    wheel = false;
    ownDepth = 0;
    lastY = 0;
    seq = 0;
    lastAt = -Infinity;
    ownOffsets = [];
  }

  return { ownScroll, ownCommand, scrollOffset, takeOwnOffsets, claimUserScroll, userScrollCount, userScrolling, userScroll, resetUserScroll };
}

/** The tracker of one list. */
export type ScrollTrack = ReturnType<typeof createScrollTrack>;

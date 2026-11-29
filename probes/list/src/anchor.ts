// The mounted TSX List owns scroll geometry. Background reads never reveal the selection, and they
// never fight the user's scrolling. See `views/RowList.tsx` for how it decides to scroll.
import { signal } from "nsh";

type Preserve = (apply: () => void, current: () => boolean) => Promise<void>;
let mounted: Preserve | null = null;

/** Scroll commands the anchor sent, and updates where it left the scroll alone because the user
 * was scrolling, the rows changed under it, or it could not tell the user's scroll from layout.
 * The probe's tests and the soak read them. */
export const anchorCorrections = signal(0);
export const anchorSkipped = signal(0);

export function registerAnchor(next: Preserve): () => void {
  mounted = next;
  return () => { if (mounted === next) mounted = null; };
}

export async function preserveAnchor(apply: () => void, current: () => boolean) {
  if (mounted) await mounted(apply, current);
  else if (current()) apply();
}

// Tests can hold the anchor at two places: before it measures the list (`setAnchorGate`), and
// before its second measurement, after the rows are published (`setAnchorGate2`).
let gate: (() => Promise<void>) | null = null;
let gate2: (() => Promise<void>) | null = null;
export function setAnchorGate(next: (() => Promise<void>) | null) { gate = next; }
export function setAnchorGate2(next: (() => Promise<void>) | null) { gate2 = next; }
export function anchorGate(): Promise<void> { return gate ? gate() : Promise.resolve(); }
/** How many updates have reached the second gate. */
export const anchorWaiting = signal(0);
export function anchorGate2(): Promise<void> {
  if (!gate2) return Promise.resolve();
  anchorWaiting.update((n) => n + 1);
  return gate2();
}

/** Resolves a frame after now. */
export function afterFrame(): Promise<void> {
  return new Promise<void>((resolve) => requestAnimationFrame(() => resolve()));
}

// The user's scrolling, from the List's events. A trackpad gesture sends drag start and end, then
// momentum start and end (nsh-platform-macos scroll.rs:2367, 2327, 2521, 2545); a mouse wheel sends
// only `onScroll` and a scroll end after it rests (scroll.rs:1205). A scroll command from the app
// ends momentum (scroll.rs:2003 calls `interrupt`), so the app must not send one meanwhile.
//
// `onScroll` carries only the offset, the sizes and the zoom (`ScrollEvent`; the platform sends
// `c.scroll(id, point, applied)` and the event has no cause, scroll.rs:951-976). Native anchoring,
// layout and the user's wheel look alike. While the app changes the rows or sends a command (an
// "own" window), the offsets reported are kept apart, and the update checks whether it can explain
// the last one from its own change. Any other movement is the user's.
// A wheel that has not sent a scroll end counts as scrolling for this long at most, in case an
// input path sends no end.
const WHEEL_LIMIT = 1000;
let dragging = false;
let momentum = false;
let seq = 0;
let lastAt = -Infinity;
let ownDepth = 0;
let wheel = false;
let lastY = 0;
let ownOffsets: number[] = [];

// What the native scroll test reads: when the user scrolled and when the app sent a command.
const trace: { at: number; kind: "user" | "command" }[] = [];
function note(kind: "user" | "command") { if (trace.length < 20000) trace.push({ at: performance.now(), kind }); }
/** The user's scroll events and the app's scroll commands, in order, with their times. */
export function scrollTrace(): readonly { at: number; kind: "user" | "command" }[] { return trace; }
/** Records that the app sent a scroll command now. */
export function noteCommand() { note("command"); }

/** Opens (true) or closes (false) a window in which scroll events are the app's own. */
export function ownScroll(on: boolean) {
  ownDepth = Math.max(0, ownDepth + (on ? 1 : -1));
  if (ownDepth === 0) ownOffsets = [];
}
/** Runs an app scroll command. Its scroll events, up to a frame later, are not the user's. */
export function ownCommand(run: () => void) {
  ownScroll(true);
  try { run(); } finally { void afterFrame().then(() => ownScroll(false)); }
}
/** The offset the List last reported. */
export function scrollOffset(): number { return lastY; }
/** The offsets reported in an own window since the last call. */
export function takeOwnOffsets(): number[] { const out = ownOffsets; ownOffsets = []; return out; }
/** The update could not explain a movement: it was the user's. */
export function claimUserScroll() { seq++; wheel = true; lastAt = performance.now(); note("user"); }
/** How many scroll events the user's input has made so far. */
export function userScrollCount(): number { return seq; }
/** Whether the user is scrolling now: a drag, momentum, or a wheel that has not rested. */
export function userScrolling(): boolean {
  return dragging || momentum || (wheel && performance.now() - lastAt < WHEEL_LIMIT);
}
/** The List's handlers that tell what the user does. */
export const userScroll = {
  onScroll(e: { offset: { y: number } }) {
    // A report without a new offset is layout, not scrolling.
    if (e.offset.y === lastY) return;
    lastY = e.offset.y;
    if (ownDepth > 0) { if (ownOffsets.length < 1000) ownOffsets.push(e.offset.y); return; }
    claimUserScroll();
  },
  onScrollDragStart() { dragging = true; },
  onScrollDragEnd() { dragging = false; },
  onMomentumStart() { momentum = true; },
  onMomentumEnd() { momentum = false; },
  onScrollEnd() { dragging = false; momentum = false; wheel = false; },
};

/** Forgets the user's scrolling. A new list starts with none, whatever the old one did. */
export function resetUserScroll() {
  dragging = false; momentum = false; wheel = false; ownDepth = 0; lastY = 0; seq = 0; lastAt = -Infinity;
  ownOffsets = [];
}

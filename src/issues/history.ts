// The back and forward history of the details pane (story 4.2). Pure data, no NSH calls: the state
// (`relations-state.ts`) keeps one `History` in a signal and a test checks the rules here.
//
// The rules:
// - A step is an issue ID and the place in the pane: the relationship that had the cursor and the
//   scroll position. Only IDs and numbers: no rows, no details, nothing saved to disk.
// - Opening an issue on purpose (an entry, a palette action, Enter in the list) records a step at once.
//   Changing the list selection by hand records one only after the issue stayed shown for
//   `DWELL_MS` (`relations-state.ts`), so a quick j/k never fills the history.
// - A new step after going back drops every step that came after the current one (the forward history).
// - At most `MAX_STEPS` steps stay. The oldest go first.
// - The same issue twice in a row is one step.

/** The most steps kept. */
export const MAX_STEPS = 100;

/** Where the person was in the pane: the entry with the cursor, and the first visible row. */
export interface Place {
  /** The entry ID that had the cursor, or `null`. */
  active: string | null;
  /** The key of the pane's first visible row, or `null` for the top. */
  rowKey: string | null;
  /** How far past the start of that row the viewport starts. */
  offset: number;
}

/** The top of the pane, with no cursor. */
export const TOP: Place = { active: null, rowKey: null, offset: 0 };

/** One step. */
export interface Step {
  /** The issue ID. */
  id: string;
  /** Where the person was in it. */
  place: Place;
}

/** The steps and the current one. `at` is -1 when there are none. */
export interface History {
  readonly steps: readonly Step[];
  readonly at: number;
}

export const EMPTY: History = { steps: [], at: -1 };

/** The current step, or `null`. */
export const current = (h: History): Step | null => h.steps[h.at] ?? null;

export const canBack = (h: History): boolean => h.at > 0;
export const canForward = (h: History): boolean => h.at >= 0 && h.at < h.steps.length - 1;

/** Saves where the person is in the current step. */
export function place(h: History, now: Place): History {
  const step = current(h);
  if (step === null) return h;
  const steps = h.steps.slice();
  steps[h.at] = { ...step, place: now };
  return { steps, at: h.at };
}

/** Records `id` as the new current step. The forward history goes. The same issue as the current step
 * changes nothing. Past `MAX_STEPS` the oldest step goes. */
export function record(h: History, id: string, now: Place = TOP): History {
  if (current(h)?.id === id) return h;
  const steps = [...h.steps.slice(0, h.at + 1), { id, place: now }];
  const extra = Math.max(0, steps.length - MAX_STEPS);
  return { steps: steps.slice(extra), at: steps.length - extra - 1 };
}

/** One step back, or `null` at the start. */
export function back(h: History): History | null {
  return canBack(h) ? { steps: h.steps, at: h.at - 1 } : null;
}

/** One step forward, or `null` at the end. */
export function forward(h: History): History | null {
  return canForward(h) ? { steps: h.steps, at: h.at + 1 } : null;
}

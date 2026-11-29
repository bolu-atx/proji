// The sizes of the layout, in points (docs/design.md, "Layout"), and the rule that keeps a pane
// inside them. No NSH calls.

/** The rail's width. It does not resize. */
export const RAIL_WIDTH = 64;

/** The smallest window. */
export const MIN_WINDOW = { width: 1000, height: 640 } as const;

/** The widths a resizable pane may have, and the one it starts with. */
export interface PaneRange {
  readonly min: number;
  readonly max: number;
  readonly initial: number;
}

export const SIDEBAR: PaneRange = { min: 180, max: 360, initial: 224 };
export const DETAILS: PaneRange = { min: 280, max: 480, initial: 320 };

/** The smallest width of the main area. The sidebar and the details pane cannot take it. */
export const MAIN_MIN = 320;

/** How far one press of "wider" or "narrower" moves a divider. */
export const RESIZE_STEP = 16;

/** The width a pane may have: inside its range, and leaving the main area its minimum. `group` is
 * the width of the panes together (0 until it is laid out), `others` the width of the other
 * resizable panes that show. The range wins when the window is too narrow for it. */
export function limitWidth(range: PaneRange, wanted: number, group: number, others: number): number {
  const room = group > 0 ? group - MAIN_MIN - others : Infinity;
  const max = Math.max(range.min, Math.min(range.max, room));
  return Math.min(max, Math.max(range.min, wanted));
}

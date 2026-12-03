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

// No fixed maximum: a side pane may grow as far as the window allows, and the main area always keeps
// `MAIN_MIN` (`limitWidth`, `fitWidths`).
export const SIDEBAR: PaneRange = { min: 180, max: Number.POSITIVE_INFINITY, initial: 224 };
export const DETAILS: PaneRange = { min: 280, max: Number.POSITIVE_INFINITY, initial: 320 };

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

/** The widths the side panes show. `wanted` are the widths the person chose (kept, so they come back
 * when there is room); `group` is the width of the panes together (0 until laid out). The main area
 * keeps `MAIN_MIN`. When the panes are too wide for that, the sidebar gives way first, down to its
 * minimum, then the details pane down to its minimum: the sidebar is navigation that reads fine
 * narrow, and the details pane holds the issue text. The two minimums and `MAIN_MIN` always fit in
 * the smallest window (180 + 280 + 320 = 780, and the panes together have 936). A hidden sidebar
 * takes no width. */
export function fitWidths(
  group: number,
  wanted: { readonly sidebar: number; readonly details: number },
  sidebarShows: boolean,
): { sidebar: number; details: number } {
  let sidebar = sidebarShows ? Math.min(SIDEBAR.max, Math.max(SIDEBAR.min, wanted.sidebar)) : 0;
  let details = Math.min(DETAILS.max, Math.max(DETAILS.min, wanted.details));
  if (group <= 0) return { sidebar, details };
  let excess = sidebar + details + MAIN_MIN - group;
  if (excess > 0 && sidebarShows) {
    const give = Math.min(excess, sidebar - SIDEBAR.min);
    sidebar -= give;
    excess -= give;
  }
  if (excess > 0) details = Math.max(DETAILS.min, details - excess);
  return { sidebar, details };
}

/** A saved sidebar width: a whole number of points that the sidebar may have, or `null` for a missing, old or bad value. */
export function parseSidebarWidth(value: unknown): number | null {
  if (typeof value !== "string" || !/^[0-9]{1,5}$/.test(value)) return null;
  const width = Number(value);
  return width >= SIDEBAR.min && width <= 4000 ? width : null;
}

// The sizes of the timeline, in points (docs/design.md, "Layout").

import { ROW_H } from "../issues/sizes";

export { ROW_H };
/** The height of the date headings: "Today" on the first line, the dates on the second. */
export const HEADING_H = 44;
/** The height of the timeline's header (title, count, buttons): the same as the other views. */
export const HEADER_H = 44;
/** The height of a bar, and its top inside a row. */
export const BAR_H = 16;
export const BAR_TOP = (ROW_H - BAR_H) / 2;
/** Rows asked beyond the viewport on each side. Rust adds its own two. */
export const PAD_ROWS = 10;
/** A new frame is asked when the viewport comes this near the edge of the rows a frame covers. */
export const EDGE_ROWS = 3;
/** The panes together are narrower than this: the details pane opens over the dates, not beside them. */
export const OVERLAY_BELOW = 1100;
/** The panes together are narrower than this: the sidebar starts hidden in the timeline. */
export const SIDEBAR_HIDDEN_BELOW = 1100;
/** The width of the overlay of the details. */
export const OVERLAY_W = 360;
/** Wheel notches ("lines") are this many points. */
export const LINE_POINTS = 16;

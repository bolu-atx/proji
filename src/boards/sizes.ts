// The sizes of Planning and Sprint, in points (docs/design.md, "Layout").

/** The height of a Planning item: a group header, an issue row and the sentence of an empty group all have it, so the list knows where an item is. */
export const PLAN_H = 36;
/** The width of a Sprint lane and the gap between lanes. */
export const LANE_W = 288;
export const LANE_GAP = 12;
/** The height of a Sprint card, and the gap below it. A card has four lines: the key row (16: a
 * 14 point icon beside 12 point text on a 16 point line), the title (13 point on a 20 point line),
 * the epic (12 point on a 16 point line) and the assignee row (20 with markers, 16 without). That
 * is 72 points, plus three 8 point gaps, 16 points of padding and a 2 point border: 114. The card
 * keeps an 8 point margin below it, so the lists scroll by 122. */
export const CARD_H = 122;
export const CARD_GAP = 8;
/** The height of a lane's title. */
export const LANE_HEAD_H = 56;

// What a person can do. The keys, the toolbar buttons and a press on a row all call these, so they
// cannot differ. Nothing here moves a row's state into a signal inside a row.

import { batch } from "nsh";

import { remeasure, revealRow } from "./reveal";
import {
  approach,
  indexById,
  laneWidth,
  offset,
  openRows,
  rowById,
  rows,
  selectedId,
  showBlockers,
  timeline,
  zoom,
  type Approach,
} from "./state";

/** Selects a row, and brings it into view when it is not on screen. */
export function select(id: string | null) {
  if (id === null || id === selectedId()) return;
  selectedId.set(id);
  revealRow(id);
}

/** Moves the selection by `delta` rows. It stops at the first and the last row. */
export function move(delta: number) {
  const list = rows();
  if (list.length === 0) return;
  const at = indexById().get(selectedId() ?? "");
  const next = at === undefined ? 0 : Math.min(list.length - 1, Math.max(0, at + delta));
  select(list[next].id);
}

/** Whether the row can open and close. */
export function isParent(id: string): boolean {
  return rowById().get(id)?.hasChildren === true;
}

/** Whether the row is open. A row without children is never open. */
export function isOpen(id: string): boolean {
  return openRows().has(id);
}

/** Opens a row with children. The selection stays where it is. */
export function openRow(id: string) {
  if (!isParent(id) || isOpen(id)) return;
  openRows.set(new Set(openRows()).add(id));
  remeasure();
  revealRow(selectedId());
}

/** Closes an open row. If the selected row was inside it, the selection moves to it. */
export function closeRow(id: string) {
  if (!isOpen(id)) return;
  const next = new Set(openRows());
  next.delete(id);
  // Decide before the rows change: once they are gone, the selected row is no longer in the list.
  const selected = selectedId();
  let inside = false;
  if (selected !== null && selected !== id) {
    for (let row = rowById().get(selected); row?.parentId != null; row = rowById().get(row.parentId)) {
      if (row.parentId === id) {
        inside = true;
        break;
      }
    }
  }
  batch(() => {
    openRows.set(next);
    if (inside) selectedId.set(id);
  });
  remeasure();
  revealRow(selectedId());
}

/** Opens a closed row, or closes an open one. */
export function toggleRow(id: string) {
  if (!isParent(id)) return;
  if (isOpen(id)) closeRow(id);
  else openRow(id);
}

/** `→`: opens the selected row, or goes to its first child. */
export function right() {
  const id = selectedId();
  if (id === null || !isParent(id)) return;
  if (isOpen(id)) move(1);
  else openRow(id);
}

/** `←`: closes the selected row, or goes to its parent. */
export function left() {
  const id = selectedId();
  if (id === null) return;
  if (isParent(id) && isOpen(id)) {
    closeRow(id);
    return;
  }
  const parent = rowById().get(id)?.parentId ?? null;
  select(parent);
}

/** `Space`: opens or closes the selected row. */
export function toggleSelected() {
  const id = selectedId();
  if (id !== null) toggleRow(id);
}

/** One step out (`-`) or in (`=`) the zoom. Rust keeps the anchor date in place. */
export function zoomBy(inward: boolean) {
  const data = timeline();
  if (data === null) return;
  const result = data.zoom(zoom(), inward, offset(), laneWidth(), selectedId());
  batch(() => {
    zoom.set(result.zoom);
    offset.set(result.offset);
  });
}

/** Scrolls later (`right`) or earlier dates by 80% of the viewport. Rust clamps the offset. */
export function pan(right: boolean) {
  panBy((right ? 1 : -1) * laneWidth() * 0.8);
}

/** Scrolls the dates by `dx` points (a trackpad's sideways swipe). Rust clamps the offset. */
export function panBy(dx: number) {
  const data = timeline();
  if (data === null || dx === 0) return;
  offset.set(data.scrollBy(zoom(), offset(), laneWidth(), dx));
}

/** Puts today in the middle of the date lane. */
export function goToday() {
  const data = timeline();
  if (data === null) return;
  offset.set(data.todayOffset(zoom(), laneWidth()));
}

/** Shows or hides every visible row's blocker lines. The selected issue's always show. */
export function toggleBlockers() {
  showBlockers.update((shown) => !shown);
}

/** Switches between the two drawing approaches. */
export function setApproach(next: Approach) {
  approach.set(next);
}

/** Switches to the other drawing approach. */
export function toggleApproach() {
  setApproach(approach() === "views" ? "canvas" : "views");
}

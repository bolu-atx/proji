// The probe's view state. Rust owns the issues, dates, tree, blocker links and all geometry; this
// file keeps only what a person chose: the open rows, the selection, the zoom, the horizontal
// offset, whether blocker lines all show, and which of the two drawing approaches shows.
//
// Rows are kept by issue ID, never by position: a `List` reuses its row views for other issues.

import { batch, computed, signal, untracked } from "nsh";
import { Timeline, type Frame, type Row } from "timeline-native";

import { ROW_H } from "./metrics";

/** The two ways to draw the date lane. */
export type Approach = "views" | "canvas";

/** The probe's data, or nothing until it is loaded. */
export const timeline = signal<Timeline | null>(null);
/** Why the data could not be loaded. */
export const loadError = signal<string | null>(null);
/** The IDs of the open rows. */
export const openRows = signal<ReadonlySet<string>>(new Set());
/** The selected issue's ID. */
export const selectedId = signal<string | null>(null);
/** The zoom level's name, as Rust names it. */
export const zoom = signal("month");
/** The horizontal offset of the date lane, in points. */
export const offset = signal(0);
/** The date lane's width, in points. */
export const laneWidth = signal(0);
/** The height of the scrolling area, in points: it decides how many rows a frame asks for. */
export const bodyHeight = signal(0);
/** How far the list is scrolled, in points. */
export const scrollY = signal(0);
/** The first open row that is at the top of the viewport. */
export const firstRow = computed(() => Math.max(0, Math.floor(scrollY() / ROW_H)));
/** The top of an open row in the viewport. It includes the part of the first row that is scrolled
 * away, so the shared layers stay level with the list between whole rows. */
export const rowTop = (index: number) => index * ROW_H - scrollY();
/** Whether every visible row's blocker lines show, not only the selected issue's. */
export const showBlockers = signal(false);
/** Which drawing approach shows. */
export const approach = signal<Approach>("views");

/** How many rows to ask for: the screen's rows and two more for the half rows at its edges. */
export const visibleRows = computed(() => Math.max(1, Math.ceil(bodyHeight() / ROW_H) + 2));

/** The open rows, in tree order. `rows` is where Rust flattens the tree for this open state, once. */
export const rows = computed<readonly Row[]>(() => {
  const data = timeline();
  if (data === null) return [];
  return data.rows([...openRows()]);
});

/** Where each open row is, by ID. */
export const indexById = computed(() => {
  const map = new Map<string, number>();
  rows().forEach((row, index) => map.set(row.id, index));
  return map;
});

/** The rows by ID, for the name column's keyboard actions. */
export const rowById = computed(() => {
  const map = new Map<string, Row>();
  for (const row of rows()) map.set(row.id, row);
  return map;
});

/** What to draw now. Rust builds it from the visible rows only. */
export const frame = computed<Frame>(() => {
  const data = timeline();
  // Read the rows first: the frame queries the open state this made.
  rows();
  if (data === null) return EMPTY_FRAME;
  return data.frame({
    zoom: zoom(),
    firstRow: firstRow(),
    rowCount: visibleRows(),
    offset: offset(),
    width: laneWidth(),
    selected: selectedId(),
    showAllBlockers: showBlockers(),
  });
});

/** The drawing of each visible row, by issue ID. */
export const drawById = computed(() => {
  const map = new Map<string, Frame["rows"][number]>();
  for (const row of frame().rows) map.set(row.id, row);
  return map;
});

/** A frame with nothing in it, before the data loads. */
const EMPTY_FRAME: Frame = {
  rows: [],
  headings: [],
  grid: [],
  weekends: [],
  todayX: null,
  blocks: [],
  markers: [],
  contentWidth: 0,
  firstRow: 0,
  rowCount: 0,
  selectedRow: null,
  zoom: "month",
  summary: "no data",
};

/** Loads the probe's data from Rust. Every parent starts open, and the first row is selected. */
export function load() {
  // The app runs inside its window's content binding, so a signal read in its body would build the
  // whole app again. Loading must not subscribe to anything.
  untracked(() => {
    void read();
  });
}

async function read() {
  try {
    const data = await Timeline.open();
    const open = new Set(data.parentIds());
    const all = data.rows([...open]);
    batch(() => {
      loadError.set(null);
      timeline.set(data);
      openRows.set(open);
      selectedId.set(all[0]?.id ?? null);
      zoom.set("month");
      offset.set(0);
    });
  } catch (error) {
    batch(() => {
      timeline.set(null);
      openRows.set(new Set());
      selectedId.set(null);
      loadError.set(error instanceof Error ? error.message : String(error));
    });
  }
}

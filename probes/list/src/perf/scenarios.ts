// The measured scenarios. Each one drives the app through the same functions that the keys and the
// mouse call (`actions.ts`), so a run is the same on every machine and needs no person.
//
// A run calls the handlers directly. It does NOT send key events, so it does not include the time
// that a key press takes to reach the app: see `timing` in the results file.

import { batch } from "nsh";

import { close, move, open, switchLayout, update100 } from "../actions";
import { buildTree, flatten, groupByStatus, largestParent, parentIds, type Header } from "../model";
import { scrollToOffset } from "../reveal";
import { closedGroups, expanded, indexById, issues, items, layout, order, selectedId, tree, treeImpl, load } from "../state";
import type { Variant } from "../variants";
import { finishTimes, nextFrame, settle, sleep, timeAction, type Times } from "./frames";

/** The samples of one measured thing, one array for each time of `Times` (see `frames.ts`). */
export interface Series {
  handler: number[];
  firstCallback: number[];
  secondCallback: number[];
  afterReveal: number[];
}

function newSeries(): Series {
  return { handler: [], firstCallback: [], secondCallback: [], afterReveal: [] };
}

function push(series: Series, t: Times) {
  series.handler.push(t.handler);
  series.firstCallback.push(t.firstCallback);
  series.secondCallback.push(t.secondCallback);
  series.afterReveal.push(t.afterReveal);
}

/** Warm-up samples that are taken and thrown away before each measured scenario. */
export const WARMUP = 3;

/** The pause that keeps a sample apart from the work of the last one. */
const GAP_MS = 120;

/** The time between two key repeats of a held key: macOS repeats about 30 times a second. */
const REPEAT_MS = 33;

/** How many samples `key-repeat` takes at least, whatever the number of runs says. */
export const KEY_REPEAT_MIN = 60;

/** How far down the list the scrolling scenario starts: past the first screen (about 20 rows). */
const SCROLL_START_ROWS = 45;

/** Stops the run, with a message that names the scenario, when it does not do what its name says.
 * The checks run in the setup and between samples, never inside a timed part. */
function ensure(condition: boolean, scenario: string, message: string) {
  if (!condition) throw new Error(`scenario ${scenario}: ${message}`);
}

/** The place of the selected row in the rows that show. */
function position(): number {
  return indexById().get(selectedId() ?? "") ?? -1;
}

/** Shows `variant` with every parent open, the order by key, and a row selected. `at` is where in the
 * list the selection starts: `first`, `middle`, or the ID of a row. */
export async function show(variant: Variant, at: "first" | "middle" | string = "middle") {
  batch(() => {
    order.set("key");
    layout.set(variant === "status" ? "status" : "tree");
    if (variant !== "status") treeImpl.set(variant);
    expanded.set(new Set(parentIds(tree())));
    closedGroups.set(new Set());
  });
  const rows = items();
  const id = at === "first" ? rows[0].id : at === "middle" ? rows[rows.length >> 1].id : at;
  selectedId.set(id);
  await settle();
}

/** `warmup` and then `count` samples of `act`, one at a time. `check` runs after each sample, outside
 * the timed part. */
async function sample(count: number, act: (i: number) => void, check: (i: number) => void): Promise<Series> {
  const out = newSeries();
  for (let i = 0; i < WARMUP + count; i++) {
    const t = await timeAction(() => act(i));
    check(i);
    if (i >= WARMUP) push(out, t);
    await sleep(GAP_MS);
  }
  return out;
}

/** The selection moves down and up between two rows in the middle of the list. Both rows are on
 * screen, so the list does not scroll. Each move calls `move`, which j, k and the arrows call. */
export async function selectBetweenTwoRows(variant: Variant, runs: number): Promise<Series> {
  const name = `${variant}/select-between-two-rows`;
  await show(variant, "middle");
  let before = selectedId();
  return sample(
    runs,
    (i) => move(i % 2 === 0 ? 1 : -1),
    () => {
      ensure(selectedId() !== before, name, "the selection did not move");
      before = selectedId();
    },
  );
}

/** Every measured move goes down to a row that was not on screen, so the list scrolls by one row
 * each time. The setup moves down past the first screen first, so that the selected row is at the
 * bottom edge. */
export async function selectScrollingDown(variant: Variant, runs: number): Promise<Series> {
  const name = `${variant}/select-scrolling-down`;
  await show(variant, "first");
  for (let i = 0; i < SCROLL_START_ROWS; i++) {
    move(1);
    await nextFrame();
  }
  await settle();
  const start = position();
  ensure(start === SCROLL_START_ROWS, name, `setup left the selection at row ${start}, not ${SCROLL_START_ROWS}`);
  ensure(items().length > start + WARMUP + runs + 5, name, "the list has too few rows below the start");
  let was = start;
  return sample(
    runs,
    () => move(1),
    () => {
      ensure(position() === was + 1, name, "a move did not go down one row");
      was = position();
    },
  );
}

/** A held key: one move every 33 ms, down the list from the top, past the end of the first screen.
 * It calls `move` on a timer: it does not hold a real key. A sample's frame waits do not stop the next
 * move, so the samples overlap. It takes `max(KEY_REPEAT_MIN, runs)` samples, not `runs`. */
export async function keyRepeat(variant: Variant, runs: number): Promise<Series> {
  const name = `${variant}/key-repeat`;
  await show(variant, "first");
  const count = Math.max(KEY_REPEAT_MIN, runs);
  const out = newSeries();
  const pending: Promise<void>[] = [];
  for (let i = 0; i < count; i++) {
    const was = position();
    const start = performance.now();
    move(1);
    const handler = performance.now() - start;
    ensure(position() === was + 1, name, "a move did not go down one row");
    pending.push(finishTimes(start, handler).then((t) => push(out, t)));
    await sleep(REPEAT_MS);
  }
  await Promise.all(pending);
  await settle();
  ensure(position() === count, name, `the selection ended at row ${position()}, not ${count}`);
  return out;
}

/** Closes and opens `id` (a parent or a group) `runs` times. Two series. The setup does one untimed
 * round and fails the run when fewer than 500 rows go and come back. */
async function openClose(name: string, id: string, runs: number): Promise<{ close: Series; open: Series }> {
  const full = items().length;
  close(id);
  await settle();
  const closed = items().length;
  ensure(full - closed >= 500, name, `closing hid ${full - closed} rows, not at least 500`);
  open(id);
  await settle();
  ensure(items().length === full, name, "opening did not bring every row back");
  const result = { close: newSeries(), open: newSeries() };
  for (let i = 0; i < WARMUP + runs; i++) {
    const closing = await timeAction(() => close(id));
    ensure(items().length === closed, name, "closing changed the rows another way than at first");
    await sleep(GAP_MS);
    const opening = await timeAction(() => open(id));
    ensure(items().length === full, name, "opening did not bring every row back");
    await sleep(GAP_MS);
    if (i >= WARMUP) {
      push(result.close, closing);
      push(result.open, opening);
    }
  }
  return result;
}

/** Closes and opens the largest parent (500 children) in the tree layout. Two series. */
export async function openCloseLargest(variant: Variant, runs: number): Promise<{ close: Series; open: Series }> {
  const name = `${variant}/open-close-largest-parent`;
  const largest = largestParent(tree());
  ensure(largest !== null && largest.children.length >= 500, name, `the largest parent has ${largest?.children.length ?? 0} children, not 500`);
  await show(variant, (largest as NonNullable<typeof largest>).id);
  return openClose(name, (largest as NonNullable<typeof largest>).id, runs);
}

/** Closes and opens the largest status group in the status layout. Two series. */
export async function openCloseLargestGroup(runs: number): Promise<{ close: Series; open: Series }> {
  const name = "status/open-close-largest-group";
  await show("status", "first");
  let largest: Header | null = null;
  for (const item of items()) {
    if (item.kind === "header" && (largest === null || item.count > largest.count)) largest = item;
  }
  ensure(largest !== null, name, "there is no group");
  const id = (largest as Header).id;
  selectedId.set(id);
  await settle();
  return openClose(name, id, runs);
}

/** Switches from the tree layout (drawn the way `variant` says) to the status layout and back. Two
 * series. The setup fails the run when a switch leaves the rows as they were. */
export async function switchLayouts(variant: Exclude<Variant, "status">, runs: number): Promise<{ toStatus: Series; toTree: Series }> {
  const name = `${variant}/switch-layout`;
  await show(variant, "middle");
  const treeRows = items();
  switchLayout();
  await settle();
  const statusRows = items();
  ensure(layout() === "status", name, "the first switch did not show the status layout");
  ensure(statusRows !== treeRows && statusRows.length !== treeRows.length, name, "the status layout has the rows of the tree layout");
  ensure(statusRows.some((r) => r.kind === "header") && !treeRows.some((r) => r.kind === "header"), name, "the layouts do not differ in their headers");
  switchLayout();
  await settle();
  ensure(layout() === "tree" && items().length === treeRows.length, name, "switching back did not bring the tree rows back");
  const result = { toStatus: newSeries(), toTree: newSeries() };
  for (let i = 0; i < WARMUP + runs; i++) {
    const toStatus = await timeAction(switchLayout);
    ensure(layout() === "status" && items().length === statusRows.length, name, "a switch to status did not show the status rows");
    await settle();
    const toTree = await timeAction(switchLayout);
    ensure(layout() === "tree" && items().length === treeRows.length, name, "a switch to tree did not show the tree rows");
    await settle();
    if (i >= WARMUP) {
      push(result.toStatus, toStatus);
      push(result.toTree, toTree);
    }
  }
  return result;
}

/** The gaps between frame callbacks while the selection moves one row each frame, down 150 rows.
 * It is information: a person judges the stutter by scrolling. */
export async function scrollBySelection(variant: Variant): Promise<number[]> {
  await show(variant, "first");
  const gaps: number[] = [];
  let last = await nextFrame();
  for (let i = 0; i < 150; i++) {
    move(1);
    const now = await nextFrame();
    gaps.push(now - last);
    last = now;
  }
  await settle();
  return gaps;
}

/** The gaps between frame callbacks while the list scrolls 30 points each frame, down and up. Only
 * the list views have a scroll position that the app can set. It is information. */
export async function scrollByOffset(variant: Variant): Promise<number[] | null> {
  await show(variant, "first");
  if (!scrollToOffset(0)) return null;
  const gaps: number[] = [];
  let last = await nextFrame();
  for (let step = 0; step < 300; step++) {
    const offset = (step < 150 ? step : 300 - step) * 30;
    scrollToOffset(offset);
    const now = await nextFrame();
    gaps.push(now - last);
    last = now;
  }
  scrollToOffset(0);
  await settle();
  return gaps;
}

/** How long TSX takes to build the tree and both layouts' rows from the 5,000 issues, in ms. These
 * run in the QuickJS thread, so they are the work a layout switch or a reorder starts with. */
export function modelWork(repeats: number): Record<string, number[]> {
  const out: Record<string, number[]> = { buildTree: [], flattenAllOpen: [], groupByStatus: [] };
  const rows = issues();
  for (let i = 0; i < repeats; i++) {
    let t = performance.now();
    const built = buildTree(rows, "key");
    out.buildTree.push(performance.now() - t);
    const all = new Set(parentIds(built));
    t = performance.now();
    flatten(built.roots, all);
    out.flattenAllOpen.push(performance.now() - t);
    t = performance.now();
    groupByStatus(rows, built, "key", new Set());
    out.groupByStatus.push(performance.now() - t);
  }
  return out;
}

/** Reload or replace 100 issues through the real TSX action path, with no speed target. */
export async function dataChange(variant: Exclude<Variant, "status">, action: "reload" | "update", runs: number): Promise<Series> {
  await show(variant, "first");
  return sample(runs, () => action === "reload" ? load() : update100(), () => {
    ensure(issues().length === 5000, `${variant}/${action}`, "fixture count changed");
  });
}

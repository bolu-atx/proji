// The tree layout as a flat `List`, and the status layout as a `List` with sticky headers. Both
// are one component: the rows are already flat (`items` in `state.ts`). The fixed row heights let
// this file decide whether the selected row is in view, and the list scrolls to it natively.

import { cleanup, computed, List, type ListRef } from "nsh";

import { afterFrame, anchorCorrections, anchorGate, anchorGate2, anchorSkipped, claimUserScroll, noteCommand, ownCommand, ownScroll, registerAnchor, resetUserScroll, scrollOffset, takeOwnOffsets, userScroll, userScrollCount, userScrolling } from "../anchor";

import { HEADER_H, ROW_H } from "../metrics";
import type { Item } from "../model";
import { setOffsetScroller, setScroller } from "../reveal";
import { RowContent } from "../rows";
import { indexById, items, selectedId, type Layout } from "../state";

export function RowList(props: { layout: Layout }) {
  let list: ListRef | undefined;
  // The size of the viewport, as the list last reported it.
  let viewport = 0;
  // Only the newest request to show a row may scroll: an older one measured an older state. The
  // older one settles when it is replaced, and every open one settles when the view goes away.
  let latest = 0;
  const open = new Set<() => void>();
  cleanup(() => {
    latest++;
    open.forEach((settle) => settle());
    open.clear();
  });

  const height = (item: Item) => (item.kind === "header" ? HEADER_H : ROW_H);
  const headers = computed(() => {
    const out: number[] = [];
    items().forEach((item, index) => {
      if (item.kind === "header") out.push(index);
    });
    return out;
  });

  // Scrolls the shortest way that shows row `id` in full. The list knows where its viewport starts
  // (`measureScrollPosition`: a row and how far into it). The row heights are fixed, so the rest
  // follows from them. Positions in points are not used: the list lays out rows it has not
  // measured with `estimatedItemSize`, and the header rows are shorter than that.
  // In the status layout the group's header is stuck over the top of the list, so a row must
  // clear it. The promise settles when the scroll is requested or found not needed.
  const show = (id: string): Promise<void> => {
    const index = indexById().get(id);
    // Before the first layout the list scrolls to the selected row by `initialScrollIndex`.
    if (index === undefined || list === undefined || viewport === 0) return Promise.resolve();
    const ticket = ++latest;
    const rows = items();
    const current = list;
    return new Promise<void>((resolve) => {
      const settle = () => {
        open.delete(settle);
        resolve();
      };
      // A newer request replaces the older ones: they have nothing left to do.
      open.forEach((older) => older());
      open.add(settle);
      current.measureScrollPosition().then((at) => {
        if (ticket === latest && at !== null) {
          const stuck = props.layout === "status" && rows[index]?.kind === "issue" ? HEADER_H : 0;
          // Where row `index` starts, in points from the top of the viewport.
          let top = -at.offset;
          if (index >= at.index) {
            for (let i = at.index; i < index && top <= viewport; i++) top += height(rows[i]);
          } else {
            top = -1;
          }
          const bottom = top + height(rows[index]);
          if (index < at.index || top < stuck) {
            ownCommand(() => current.scrollToIndex({ index, animated: false, viewPosition: 0, viewOffset: stuck }));
          } else if (bottom > viewport) {
            ownCommand(() => current.scrollToIndex({ index, animated: false, viewPosition: 1 }));
          }
        }
        settle();
      }, settle);
    });
  };
  // A background update keeps the first visible row where it is, without fighting the user.
  // The List anchors some changes itself: a change above the first row that starts in the viewport
  // of a list scrolled past its start (core/list.rs:615-650, 825-905). It drops the anchor when that
  // row is removed in one splice or moves (list.rs:629-636), so the update measures, publishes, and
  // measures again, and sends a scroll command only when the row ended elsewhere. It sends none
  // when the list is at its start (rows that arrive there show, as in the List), when the rows
  // changed during the wait (the user opened or closed one), or when the user scrolls. A scroll
  // command ends the platform's momentum (nsh-platform-macos scroll.rs:2003), so it must never
  // follow the user's own scroll.
  resetUserScroll();
  let alive = true;
  cleanup(() => { alive = false; });
  // Where the top of row `index` is, in points from the top of the viewport, in `rows`.
  const topOf = (rows: readonly Item[], at: { index: number; offset: number }, index: number) => {
    let top = -at.offset;
    if (index >= at.index) for (let i = at.index; i < index; i++) top += height(rows[i]);
    else for (let i = index; i < at.index; i++) top -= height(rows[i]);
    return top;
  };
  // Whether offset `y` is what keeping some row of the old viewport in place would give: `offset0`
  // plus how far that row's top moved between the old rows and the new ones.
  const explained = (y: number, offset0: number, old: readonly Item[], rows: readonly Item[], first: number) => {
    const newIndex = indexById();
    const oldTops: number[] = [];
    let top = 0;
    for (const row of old) { oldTops.push(top); top += height(row); }
    const newTops: number[] = [];
    top = 0;
    for (const row of rows) { newTops.push(top); top += height(row); }
    const limit = (oldTops[first] ?? 0) + viewport + ROW_H;
    for (let i = first; i < old.length && oldTops[i] <= limit; i++) {
      const to = newIndex.get(old[i].id);
      if (to !== undefined && Math.abs(y - (offset0 + newTops[to] - oldTops[i])) < 1.5) return true;
    }
    return false;
  };
  cleanup(registerAnchor(async (apply, current) => {
    const ref = list;
    let before = items();
    let at: { index: number; offset: number } | null = null;
    let seen = userScrollCount();
    let stable = false;
    for (let attempt = 0; attempt < 3 && !stable; attempt++) {
      before = items();
      seen = userScrollCount();
      await anchorGate();
      at = ref ? await ref.measureScrollPosition() : null;
      if (!current()) return;
      stable = items() === before;
    }
    const quiet = seen === userScrollCount() && !userScrolling();
    // Where the offset was before this update, to explain the offsets it reports.
    const offset0 = scrollOffset();
    takeOwnOffsets();
    ownScroll(true);
    try {
      apply();
      if (!alive || !ref || !at) return;
      if (!stable || !quiet) { anchorSkipped.update((n) => n + 1); return; }
      if (at.index === 0 && at.offset <= 0) return;
      const next = indexById();
      let fromTop = -at.offset;
      let target = -1;
      for (let i = at.index; i < before.length; i++) {
        const index = next.get(before[i].id);
        if (index !== undefined && before[i].kind === "issue") { target = index; break; }
        fromTop += height(before[i]);
      }
      if (target < 0) return;
      await anchorGate2();
      const after = await ref.measureScrollPosition();
      if (!current() || !alive || !after) return;
      const rows = items();
      // The List reports the offset it moved to when it anchors a row or lays out. The report has
      // no cause, so the offset must be one that this change explains: a row that was in view
      // before and now sits where it sat, or, in an anchoring move, at its old place in the
      // viewport. Any other offset is the user's scroll, which a command must not undo.
      const moved = takeOwnOffsets();
      if (moved.length > 0 && !explained(moved[moved.length - 1], offset0, before, rows, at.index)) {
        claimUserScroll();
        anchorSkipped.update((n) => n + 1);
        return;
      }
      if (userScrolling()) { anchorSkipped.update((n) => n + 1); return; }
      if (Math.abs(topOf(rows, after, target) - fromTop) < 1.5) return;
      noteCommand();
      ref.scrollToIndex({ index: target, viewOffset: fromTop, animated: false });
      anchorCorrections.update((n) => n + 1);
    } finally {
      // The List reports the scroll of this update in the same frame or just after it.
      await afterFrame();
      ownScroll(false);
    }
  }));
  cleanup(setScroller(show));
  cleanup(setOffsetScroller((offset) => ownCommand(() => list?.scrollToOffset({ offset, animated: false }))));

  return (
    <List
      ref={list}
      testID="list"
      role="tree"
      accessibilityLabel="Issues"
      class="flex-1"
      each={items()}
      keyExtractor={(item) => item.id}
      estimatedItemSize={ROW_H}
      stickyHeaderIndices={props.layout === "status" ? headers() : undefined}
      initialScrollIndex={indexById().get(selectedId() ?? "")}
      onScroll={userScroll.onScroll}
      onScrollDragStart={userScroll.onScrollDragStart}
      onScrollDragEnd={userScroll.onScrollDragEnd}
      onMomentumStart={userScroll.onMomentumStart}
      onMomentumEnd={userScroll.onMomentumEnd}
      onScrollEnd={userScroll.onScrollEnd}
      onLayout={({ bounds }) => {
        viewport = bounds.size.height;
      }}
    >
      {(item) => <RowContent item={item} layout={() => props.layout} semantics={true} />}
    </List>
  );
}

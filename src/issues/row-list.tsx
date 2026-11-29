// The list of rows, for both layouts: a `List` of flat rows that Rust made, with sticky group
// headers in the status layout. Row heights are fixed, so this file knows whether a row is in view
// and the list scrolls to it natively.
//
// Scrolling follows story 1.2 (probes/list/src/views/RowList.tsx, docs/nsh.md): after a background
// update the first visible row stays in place; an update never scrolls to the selection; nothing
// scrolls while the user does. Moving the selection with the keyboard scrolls it into view.

import { cleanup, computed, List, type ListRef } from "nsh";

import type { ViewRow } from "jira";

import { RowContent } from "./row";
import { afterFrame } from "./scroll-track";
import { HEADER_H, ROW_H } from "./sizes";
import type { Issues } from "./issues-state";

const height = (row: ViewRow) => (row.kind === "group" ? HEADER_H : ROW_H);

/** The rows. `issues` gives the rows, their places and the selection. */
export function RowList(props: { issues: Issues; onWidth: (width: number) => void }) {
  const { claimUserScroll, ownCommand, ownScroll, resetUserScroll, scrollOffset, takeOwnOffsets, userScroll, userScrollCount, userScrolling } = props.issues.scroll.track;
  const { registerAnchor, setScroller } = props.issues.scroll.hooks;
  let list: ListRef | undefined;
  let viewport = 0;
  let alive = true;
  let latest = 0; // only the newest request to show a row may scroll
  const waiting = new Set<() => void>();
  resetUserScroll();
  cleanup(() => {
    alive = false;
    latest++;
    waiting.forEach((settle) => settle());
    waiting.clear();
  });

  const headers = computed(() => {
    const out: number[] = [];
    props.issues.rows().forEach((row, index) => {
      if (row.kind === "group") out.push(index);
    });
    return out;
  });

  // Scrolls the shortest way that shows row `id` in full. The list knows where its viewport starts
  // (`measureScrollPosition`: a row and how far into it). The row heights are fixed, so the rest
  // follows. A sticky group header covers the top of the list in the status layout, so a row must
  // clear it.
  const show = (id: string): Promise<void> => {
    const index = props.issues.indexOf(id);
    const current = list;
    if (index === undefined || current === undefined || viewport === 0) return Promise.resolve();
    const ticket = ++latest;
    const rows = props.issues.rows();
    return new Promise<void>((resolve) => {
      const settle = () => {
        waiting.delete(settle);
        resolve();
      };
      waiting.forEach((older) => older());
      waiting.add(settle);
      current.measureScrollPosition().then((at) => {
        if (ticket === latest && at !== null) {
          const stuck = headers().length > 0 && rows[index]?.kind === "issue" ? HEADER_H : 0;
          let top = -at.offset;
          if (index >= at.index) {
            for (let i = at.index; i < index && top <= viewport; i++) top += height(rows[i]!);
          } else {
            top = -1;
          }
          const bottom = top + height(rows[index]!);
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
  cleanup(setScroller(show));

  // Where the top of row `index` is, in points from the top of the viewport.
  const topOf = (rows: readonly ViewRow[], at: { index: number; offset: number }, index: number) => {
    let top = -at.offset;
    if (index >= at.index) for (let i = at.index; i < index; i++) top += height(rows[i]!);
    else for (let i = index; i < at.index; i++) top -= height(rows[i]!);
    return top;
  };
  // Whether offset `y` is what keeping some row of the old viewport in place would give.
  const explained = (y: number, offset0: number, old: readonly ViewRow[], rows: readonly ViewRow[], first: number) => {
    const oldTops: number[] = [];
    let top = 0;
    for (const row of old) {
      oldTops.push(top);
      top += height(row);
    }
    const newTops: number[] = [];
    top = 0;
    for (const row of rows) {
      newTops.push(top);
      top += height(row);
    }
    const limit = (oldTops[first] ?? 0) + viewport + ROW_H;
    for (let i = first; i < old.length && oldTops[i]! <= limit; i++) {
      const to = props.issues.indexOf(old[i]!.id);
      if (to !== undefined && Math.abs(y - (offset0 + newTops[to]! - oldTops[i]!)) < 1.5) return true;
    }
    return false;
  };

  // A background update keeps the first visible row where it is, without fighting the user. The
  // List anchors some changes itself, but drops the anchor when that row moves. So the update
  // measures, publishes, and measures again, and sends a scroll command only when the row ended
  // elsewhere. It sends none when the list is at its start, when the rows changed during the wait,
  // or when the user scrolls.
  cleanup(
    registerAnchor(async (apply, current) => {
      const ref = list;
      let before = props.issues.rows();
      let at: { index: number; offset: number } | null = null;
      let seen = userScrollCount();
      let stable = false;
      for (let attempt = 0; attempt < 3 && !stable; attempt++) {
        before = props.issues.rows();
        seen = userScrollCount();
        await afterFrame();
        at = ref ? await ref.measureScrollPosition() : null;
        if (!current()) return;
        stable = props.issues.rows() === before;
      }
      const quiet = seen === userScrollCount() && !userScrolling();
      const offset0 = scrollOffset();
      takeOwnOffsets();
      ownScroll(true);
      try {
        apply();
        if (!alive || !ref || !at || !stable || !quiet) return;
        if (at.index === 0 && at.offset <= 0) return;
        let fromTop = -at.offset;
        let target = -1;
        for (let i = at.index; i < before.length; i++) {
          const index = props.issues.indexOf(before[i]!.id);
          if (index !== undefined && before[i]!.kind === "issue") {
            target = index;
            break;
          }
          fromTop += height(before[i]!);
        }
        if (target < 0) return;
        await afterFrame();
        const after = await ref.measureScrollPosition();
        if (!current() || !alive || !after) return;
        const rows = props.issues.rows();
        // The offset the List reports has no cause: accept only one that this change explains.
        const moved = takeOwnOffsets();
        if (moved.length > 0 && !explained(moved[moved.length - 1]!, offset0, before, rows, at.index)) {
          claimUserScroll();
          return;
        }
        if (userScrolling()) return;
        if (Math.abs(topOf(rows, after, target) - fromTop) < 1.5) return;
        ref.scrollToIndex({ index: target, viewOffset: fromTop, animated: false });
      } finally {
        await afterFrame(); // the List reports the scroll of this update in the same frame or just after
        ownScroll(false);
      }
    }),
  );

  return (
    <List
      ref={list}
      testID="list"
      role="tree"
      accessibilityLabel="Issues"
      class="flex-1"
      each={props.issues.rows()}
      keyExtractor={(row) => row.id}
      estimatedItemSize={ROW_H}
      stickyHeaderIndices={headers().length > 0 ? headers() : undefined}
      onScroll={userScroll.onScroll}
      onScrollDragStart={userScroll.onScrollDragStart}
      onScrollDragEnd={userScroll.onScrollDragEnd}
      onMomentumStart={userScroll.onMomentumStart}
      onMomentumEnd={userScroll.onMomentumEnd}
      onScrollEnd={userScroll.onScrollEnd}
      onLayout={({ bounds }) => {
        viewport = bounds.size.height;
        props.onWidth(bounds.size.width);
      }}
    >
      {(row) => <RowContent row={row} issues={props.issues} />}
    </List>
  );
}

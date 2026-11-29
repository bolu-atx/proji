// The tree layout as a flat `List`, and the status layout as a `List` with sticky headers. Both
// are one component: the rows are already flat (`items` in `state.ts`). The fixed row heights let
// this file decide whether the selected row is in view, and the list scrolls to it natively.

import { cleanup, computed, List, type ListRef } from "nsh";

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
            current.scrollToIndex({ index, animated: false, viewPosition: 0, viewOffset: stuck });
          } else if (bottom > viewport) {
            current.scrollToIndex({ index, animated: false, viewPosition: 1 });
          }
        }
        settle();
      }, settle);
    });
  };
  cleanup(setScroller(show));
  cleanup(setOffsetScroller((offset) => list?.scrollToOffset({ offset, animated: false })));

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
      onLayout={({ bounds }) => {
        viewport = bounds.size.height;
      }}
    >
      {(item) => <RowContent item={item} layout={() => props.layout} semantics={true} />}
    </List>
  );
}

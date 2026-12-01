// The Planning list: one `List` of item IDs. Heights are fixed, so this file knows whether an item is in view and the list scrolls to it
// natively. Scrolling follows story 1.2 like the other lists: after a background update the first visible item stays where it is, an
// update never scrolls to the selection, and nothing scrolls while the user does (`scroll-track.ts`). A scroll event costs one
// comparison: no signal, no call to Rust.

import { cleanup, List, type ListRef } from "nsh";

import { afterFrame } from "../issues/scroll-track";
import { PlanItemView } from "./plan-row";
import type { Planning } from "./planning-state";
import { even, revealItem } from "./reveal";
import { PLAN_H } from "./sizes";

export function PlanList(props: { planning: Planning }) {
  const planning = props.planning;
  const { track, hooks } = planning.scroll;
  let list: ListRef | undefined;
  let viewport = 0;
  let alive = true;
  track.resetUserScroll();
  const items = () => planning.read()?.items ?? [];
  cleanup(() => {
    alive = false;
  });
  cleanup(hooks.setScroller((id) => revealItem(list, track, items().indexOf(id), even(PLAN_H), viewport)));

  // A background update keeps the first visible item where it is, without fighting the user.
  cleanup(
    hooks.registerAnchor(async (apply, current) => {
      const ref = list;
      const before = items();
      await afterFrame();
      const at = ref === undefined ? null : await ref.measureScrollPosition();
      if (!current()) return;
      const quiet = !track.userScrolling();
      track.takeOwnOffsets();
      track.ownScroll(true);
      try {
        apply();
        if (!alive || ref === undefined || at === null || !quiet || (at.index === 0 && at.offset <= 0)) return;
        const first = before[at.index];
        const now = first === undefined ? -1 : items().indexOf(first);
        if (now < 0 || now === at.index) return;
        await afterFrame();
        if (!current() || !alive || track.userScrolling()) return;
        ref.scrollToIndex({ index: now, viewOffset: -at.offset, animated: false });
      } finally {
        await afterFrame(); // the List reports the scroll of this update in the same frame or just after
        track.ownScroll(false);
      }
    }),
  );

  return (
    <List
      ref={(node) => {
        list = node;
      }}
      testID="list"
      role="tree"
      accessibilityLabel="Planning"
      class="flex-1"
      each={items()}
      keyExtractor={(id) => id}
      estimatedItemSize={PLAN_H}
      onScroll={track.userScroll.onScroll}
      onScrollDragStart={track.userScroll.onScrollDragStart}
      onScrollDragEnd={track.userScroll.onScrollDragEnd}
      onMomentumStart={track.userScroll.onMomentumStart}
      onMomentumEnd={track.userScroll.onMomentumEnd}
      onScrollEnd={track.userScroll.onScrollEnd}
      onLayout={({ bounds }) => {
        viewport = bounds.size.height;
        planning.setListWidth(bounds.size.width);
      }}
    >
      {(id) => <PlanItemView id={id} planning={planning} />}
    </List>
  );
}

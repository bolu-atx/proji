// The scrolling part of the timeline: the headings, then one `List` of rows with the layers behind and in
// front of it. The List is the only thing that scrolls up and down, so names and bars never come apart.
// The dates scroll sideways by a trackpad swipe, Shift and the wheel, and the keys (all through Rust).
//
// Scrolling follows story 1.2, like the list (`issues/row-list.tsx`): after a background update the first
// visible row stays in place, an update never scrolls to the selection, and nothing scrolls while the
// user does. The tracker and the hooks belong to this view (`timeline.scroll`), not to the module, so
// they never disturb the other list. The List's keys are row NUMBERS, so a changed tree cannot be
// anchored natively: the update asks Rust where the first visible issue is now and scrolls there.

import { cleanup, List, type ListRef, View } from "nsh";

import { afterFrame } from "../issues/scroll-track";
import { ResizeEdge } from "../ui/resize-edge";
import { GanttRow } from "./gantt-row";
import { Headings, LaneBack, LaneFront } from "./gantt-layers";
import { ROW_H } from "./sizes";
import type { Timeline } from "./timeline-state";

/** The headings and the rows. */
export function GanttBody(props: { timeline: Timeline }) {
  const timeline = props.timeline;
  const { track, hooks } = timeline.scroll;
  let list: ListRef | undefined;
  let alive = true;
  track.resetUserScroll();
  cleanup(() => {
    alive = false;
    timeline.scroll.top = () => {};
    timeline.scroll.to = () => {};
  });
  timeline.scroll.top = () => track.ownCommand(() => list?.scrollToOffset({ offset: 0, animated: false }));
  timeline.scroll.to = (y) => track.ownCommand(() => list?.scrollToOffset({ offset: y, animated: false }));

  // A background update keeps the first visible row where it is, without fighting the user.
  cleanup(
    hooks.registerAnchor(async (apply, current) => {
      const ref = list;
      const at = ref === undefined ? null : await ref.measureScrollPosition();
      if (!current()) return;
      const first = at === null ? undefined : timeline.rowAt(at.index)?.id;
      const quiet = !track.userScrolling();
      track.takeOwnOffsets();
      track.ownScroll(true);
      try {
        apply();
        if (!alive || ref === undefined || at === null || first === undefined || !quiet) return;
        if (at.index === 0 && at.offset <= 0) return;
        const row = timeline.locate(first);
        if (row === null || row === at.index) return;
        await afterFrame();
        if (!current() || !alive || track.userScrolling()) return;
        ref.scrollToIndex({ index: row, viewOffset: -at.offset, animated: false });
      } finally {
        await afterFrame(); // the List reports the scroll of this update in the same frame or just after
        track.ownScroll(false);
      }
    }),
  );

  return (
    <View class="flex-1">
      <Headings timeline={timeline} />
      <View
        testID="gantt-body"
        class="relative flex-1"
        onLayout={({ bounds }) => timeline.setBody(bounds.size.width, bounds.size.height)}
        onWheel={(event) => {
          // A swipe sideways, or the wheel with Shift held, moves the dates. Up and down stay with the List.
          const dx = event.delta.x !== 0 ? event.delta.x : event.modifiers.shift ? event.delta.y : 0;
          if (dx !== 0) timeline.panBy(dx, event.deltaMode === "lines");
        }}
      >
        <LaneBack timeline={timeline} />
        <List
          ref={(node) => {
            list = node;
          }}
          testID="list"
          role="tree"
          accessibilityLabel="Timeline"
          class="flex-1"
          each={timeline.rowNumbers()}
          keyExtractor={(at) => String(at)}
          estimatedItemSize={ROW_H}
          onScroll={(event) => {
            track.userScroll.onScroll(event);
            timeline.onScrollY(event.offset.y);
          }}
          onScrollDragStart={track.userScroll.onScrollDragStart}
          onScrollDragEnd={track.userScroll.onScrollDragEnd}
          onMomentumStart={track.userScroll.onMomentumStart}
          onMomentumEnd={track.userScroll.onMomentumEnd}
          onScrollEnd={track.userScroll.onScrollEnd}
        >
          {(at) => <GanttRow at={at} timeline={timeline} />}
        </List>
        <LaneFront timeline={timeline} />
        <ResizeEdge
          testID="names-edge"
          label="Resize the name column"
          width={() => timeline.settings().names}
          onWidth={timeline.controls.setNames}
          onReset={timeline.controls.resetNames}
          style={{ left: timeline.settings().names - 4 }}
        />
      </View>
    </View>
  );
}

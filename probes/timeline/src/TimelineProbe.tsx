// The timeline probe's screen: the toolbar, the fixed headings, the scrolling rows with their date
// lane, and a hint bar. It loads the data once, binds the keys once, and owns nothing that Rust can
// work out.
//
// Both approaches share the same fixed name column and the same list, so both scroll up and down
// together. The `views` approach draws each visible row's bars as views inside that row, with one
// shared horizontal offset. The `canvas` approach draws them on one canvas behind the list, from
// the same frame. In both, the vertical scroll is the list's own.

import { List, Text, View, cleanup, effect, type ListRef } from "nsh";

import { bindKeys, hint } from "./keybindings";
import { ISSUE_W, ROW_H } from "./metrics";
import { Headings } from "./headings";
import { LaneBackground, LaneCanvas, LaneFront } from "./lane";
import { setMeasure, setScroller } from "./reveal";
import { RowView } from "./rows";
import { approach, bodyHeight, frame, laneWidth, load, loadError, offset, rows, scrollY, timeline, zoom } from "./state";
import { Toolbar } from "./toolbar";

function Notice(props: { testID: string; message: () => string; action: string; onPress: () => void }) {
  return (
    <View class="flex-1 items-center justify-center gap-3" testID={props.testID}>
      <Text class="text-sm text-foreground">{props.message()}</Text>
      <View
        class="h-7 justify-center rounded-md border border-input px-3"
        role="button"
        testID={`${props.testID}-action`}
        onPress={props.onPress}
      >
        <Text class="text-xs font-medium text-foreground">{props.action}</Text>
      </View>
    </View>
  );
}

/** The probe's screen. */
export function TimelineProbe() {
  load();
  bindKeys();
  let list: ListRef | undefined;
  // The first time the lane has a width, show today. After that, zooming keeps its own anchor.
  let centered = false;
  effect(() => {
    const data = timeline();
    const width = laneWidth();
    if (!centered && data !== null && width > 0) {
      centered = true;
      offset.set(data.todayOffset(zoom(), width));
    }
  });
  cleanup(setScroller((index) => list?.scrollToIndex({ index, animated: false, viewPosition: 0.5 })));
  // After a row above the viewport opens or closes, the frame starts where the list really starts.
  cleanup(setMeasure(() => {
    void list?.measureScrollPosition().then((at) => {
      if (at !== null) scrollY.set(at.index * ROW_H + at.offset);
    });
  }));
  const hasRows = () => rows().length > 0;
  return (
    <View testID="root" class="flex-1 bg-background">
      <Toolbar />
      <Headings />
      <If
        when={loadError() === null}
        else={<Notice testID="error" message={() => `Could not load the fake issues: ${loadError()}`} action="Try again" onPress={load} />}
      >
        <View
          class="relative flex-1"
          onLayout={({ bounds }) => {
            bodyHeight.set(bounds.size.height);
            laneWidth.set(Math.max(0, bounds.size.width - ISSUE_W));
          }}
          onWheel={(event) => {
            const dx = event.deltaMode === "lines" ? event.delta.x * 16 : event.delta.x;
            if (dx !== 0) offset.set(timeline()?.scrollBy(zoom(), offset(), laneWidth(), dx) ?? offset());
          }}
          panActivation={{ activeOffsetX: 10, failOffsetY: 10 }}
        >
          <LaneBackground />
          <If when={approach() === "canvas"}>
            <LaneCanvas />
          </If>
          <If
            when={hasRows()}
            else={<Notice testID="empty" message={() => "No rows to show."} action="Load fake issues" onPress={load} />}
          >
            <List
              ref={list}
              testID="list"
              role="tree"
              accessibilityLabel="Timeline rows"
              class="flex-1"
              each={rows()}
              keyExtractor={(row) => row.id}
              estimatedItemSize={ROW_H}
              onScroll={(event) => {
                scrollY.set(event.offset.y);
              }}
            >
              {(row) => <RowView item={row} />}
            </List>
          </If>
          <LaneFront />
        </View>
      </If>
      <View class="h-7 flex-row items-center gap-4 border-t border-border px-4">
        <Text testID="status" class="text-xs text-muted-foreground tabular-nums">
          {frame().summary}
        </Text>
        <Text testID="drawing" class="text-xs text-muted-foreground">{`${approach()} drawing`}</Text>
        <Text class="text-xs text-muted-foreground">
          {`${hint("row.next")}/${hint("row.previous")}: move   ${hint("row.open")}/${hint("row.close")}: open/close   ${hint("row.toggle")}: toggle   ${hint("view.earlier")}/${hint("view.later")}: pan   ${hint("view.zoomOut")}/${hint("view.zoomIn")}: zoom   ${hint("view.today")}: today   ${hint("blockers.toggle")}: blockers   ${hint("view.switch")}: drawing`}
        </Text>
      </View>
    </View>
  );
}

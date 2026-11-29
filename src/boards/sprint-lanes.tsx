// The lanes of the board: any number of them side by side in one sideways `Scroll`, each with its title (Rust's words, with its limit),
// and one `List` of card IDs. Card heights are fixed, so the lane knows where a card is and scrolls to it natively. A lane scrolls up and
// down by itself. The board scrolls sideways by a swipe or Shift and the wheel. Nothing scrolls while the user scrolls.

import { cleanup, List, type ListRef, Scroll, Text, View } from "nsh";
import type { ViewRef } from "nsh/types";
import type { BoardLane } from "jira";

import { Icon } from "../ui/icon";
import { revealItem } from "./reveal";
import { CARD_H, LANE_GAP, LANE_HEAD_H, LANE_W } from "./sizes";
import { SprintCard } from "./sprint-card";
import type { Sprint } from "./sprint-state";

function Lane(props: { lane: () => BoardLane; sprint: Sprint; register: (lane: number, view: ViewRef | undefined, list: ListRef | undefined, viewport: number) => void }) {
  const track = props.sprint.scroll.trackOf(props.lane().lane);
  track.resetUserScroll();
  let view: ViewRef | undefined;
  let list: ListRef | undefined;
  let viewport = 0;
  const number = props.lane().lane;
  cleanup(() => props.register(number, undefined, undefined, 0));
  const broken = () => props.lane().verdict === "broken" || props.lane().verdict === "unknown";
  return (
    <View
      testID={`lane:${props.lane().id}`}
      ref={(node) => {
        view = node;
        props.register(number, view, list, viewport);
      }}
      role="group"
      accessibilityLabel={props.lane().name}
      class="rounded-lg border border-border bg-muted/40"
      style={{ width: LANE_W }}
    >
      <View class="gap-0.5 px-3 py-2" style={{ height: LANE_HEAD_H }}>
        <View class="flex-row items-center gap-2">
          <Text class="flex-1 truncate text-[13px] font-medium text-foreground">{props.lane().title}</Text>
          <Text testID={`lane-count:${props.lane().id}`} class="shrink-0 text-xs tabular-nums text-muted-foreground">{props.lane().countText}</Text>
        </View>
        <View class="flex-row items-center gap-1">
          <If when={broken()}>
            <Icon name="triangle-alert" tone="warning" small />
          </If>
          <Text testID={`lane-limit:${props.lane().id}`} class={`flex-1 truncate text-xs ${broken() ? "text-warning" : "text-muted-foreground"}`}>
            {props.lane().warning ?? props.lane().note ?? props.lane().limitText}
          </Text>
        </View>
      </View>
      <List
        ref={(node) => {
          list = node;
          props.register(number, view, list, viewport);
        }}
        testID={`list:${props.lane().id}`}
        role="list"
        accessibilityLabel={props.lane().title}
        class="flex-1 px-2"
        each={props.lane().cards}
        keyExtractor={(id) => id}
        estimatedItemSize={CARD_H}
        onScroll={track.userScroll.onScroll}
        onScrollDragStart={track.userScroll.onScrollDragStart}
        onScrollDragEnd={track.userScroll.onScrollDragEnd}
        onMomentumStart={track.userScroll.onMomentumStart}
        onMomentumEnd={track.userScroll.onMomentumEnd}
        onScrollEnd={track.userScroll.onScrollEnd}
        onLayout={({ bounds }) => {
          viewport = bounds.size.height;
          props.register(number, view, list, viewport);
        }}
      >
        {(id) => <SprintCard id={id} sprint={props.sprint} />}
      </List>
    </View>
  );
}

export function SprintLanes(props: { sprint: Sprint }) {
  const sprint = props.sprint;
  const places = new Map<number, { view: ViewRef | undefined; list: ListRef | undefined; viewport: number }>();
  function register(lane: number, view: ViewRef | undefined, list: ListRef | undefined, viewport: number) {
    if (view === undefined && list === undefined) places.delete(lane);
    else places.set(lane, { view, list, viewport });
  }
  // The selected card stays visible: the lane comes into view sideways, and the card the shortest way up or down.
  sprint.scroll.reveal = (lane, place) => {
    const found = places.get(lane);
    if (found === undefined || sprint.scroll.userScrolling()) return;
    found.view?.reveal({ horizontal: "nearest", animated: false });
    void revealItem(found.list, sprint.scroll.trackOf(lane), place, CARD_H, found.viewport);
  };
  cleanup(() => {
    sprint.scroll.reveal = () => {};
  });
  return (
    <Scroll testID="lanes" horizontal class="flex-1" contentClass="flex-row p-3" contentStyle={{ gap: LANE_GAP }}>
      <Each of={sprint.read()?.lanes ?? []} key={(lane) => String(lane.lane)}>
        {(lane) => <Lane lane={lane} sprint={sprint} register={register} />}
      </Each>
    </Scroll>
  );
}

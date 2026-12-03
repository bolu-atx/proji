// The lanes of the board: any number of them side by side in one sideways `Scroll`, each with its title (Rust's words, with its limit),
// and one `List` of card IDs, with people's headings between them while grouped (story 7.7). The heights of cards and headings are
// fixed, so the lane knows where a card is and scrolls to it natively. A lane scrolls up and
// down by itself. The board scrolls sideways by a swipe or Shift and the wheel. Nothing scrolls while the user scrolls.

import { cleanup, computed, effect, List, type ListRef, Scroll, Text, untracked, View } from "nsh";
import type { ViewRef } from "nsh/types";
import type { BoardLane } from "jira";

import { afterFrame } from "../issues/scroll-track";
import { Icon } from "../ui/icon";
import { ResizeEdge } from "../ui/resize-edge";
import { PersonHeading } from "./person-heading";
import { revealItem, withHeadings } from "./reveal";
import { cardHeight, LANE_GAP, LANE_HEAD_H, PERSON_H } from "./sizes";
import { SprintCard } from "./sprint-card";
import type { Sprint } from "./sprint-state";

function Lane(props: { lane: () => BoardLane; sprint: Sprint; register: (lane: number, view: ViewRef | undefined, list: ListRef | undefined, viewport: number) => void }) {
  const track = props.sprint.scroll.trackOf(props.lane().lane);
  track.resetUserScroll();
  let view: ViewRef | undefined;
  let list: ListRef | undefined;
  let viewport = 0;
  const number = props.lane().lane;
  cleanup(() => {
    props.register(number, undefined, undefined, 0);
    props.sprint.drag.register(number, undefined);
  });
  const broken = () => props.lane().verdict === "broken" || props.lane().verdict === "unknown";
  return (
    <View
      testID={`lane:${props.lane().id}`}
      ref={(node) => {
        view = node;
        props.register(number, view, list, viewport);
        props.sprint.drag.register(number, node);
      }}
      role="group"
      accessibilityLabel={props.lane().name}
      class="rounded-lg border border-border bg-muted/40"
      classList={{ "border-primary bg-accent/40": props.sprint.drag.over() === number }}
      style={{ width: props.sprint.laneWidth() }}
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
        each={props.lane().items}
        keyExtractor={(id) => id}
        estimatedItemSize={cardHeight(props.sprint.display.shown())}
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
        {(id) => (
          // A List gives one component other items as it scrolls: a heading can become a card.
          <If when={props.lane().people.find((one) => one.id === id())} else={<SprintCard id={id} sprint={props.sprint} />}>
            {(heading) => <PersonHeading testID={id()} person={heading().person} height={PERSON_H} />}
          </If>
        )}
      </List>
      {/* The right edge of every lane: a drag gives all the lanes one width, kept for this board. */}
      <ResizeEdge
        testID={`lane-edge:${props.lane().id}`}
        label={`Resize the lanes, edge of ${props.lane().title}`}
        width={props.sprint.laneWidth}
        onWidth={props.sprint.controls.setLaneWidth}
        onReset={props.sprint.controls.resetLaneWidth}
        style={{ right: -4 }}
      />
    </View>
  );
}

/** The card that follows the pointer while it is dragged (#34): its key and title, 1:1 with the pointer. */
function DragGhost(props: { sprint: Sprint }) {
  const drag = props.sprint.drag;
  return (
    <If when={drag.dragging()}>
      {(now) => (
        <If when={props.sprint.cardOf(now().id)}>
          {(card) => (
            <View
              testID="drag-ghost"
              accessibilityElementsHidden
              class="gap-1 rounded-md border border-primary bg-card px-3 py-2 shadow-lg"
              style={{ position: "fixed", left: now().x - 24, top: now().y - 16, width: props.sprint.laneWidth() - 16 }}
            >
              <Text class="truncate text-xs tabular-nums text-muted-foreground">{card().key}</Text>
              <Text class="truncate text-[13px] text-foreground">{card().title}</Text>
            </View>
          )}
        </If>
      )}
    </If>
  );
}

export function SprintLanes(props: { sprint: Sprint }) {
  const sprint = props.sprint;
  const places = new Map<number, { view: ViewRef | undefined; list: ListRef | undefined; viewport: number }>();
  function register(lane: number, view: ViewRef | undefined, list: ListRef | undefined, viewport: number) {
    if (view === undefined && list === undefined) places.delete(lane);
    else places.set(lane, { view, list, viewport });
  }
  const height = computed(() => cardHeight(sprint.display.shown()));
  // The selected card stays visible: the lane comes into view sideways, and the card the shortest way up or down.
  sprint.scroll.reveal = (lane, place) => {
    const found = places.get(lane);
    if (found === undefined || sprint.scroll.userScrolling()) return;
    found.view?.reveal({ horizontal: "nearest", animated: false });
    // `place` is among the cards. The list also has headings, and the first card of a person shows with its heading.
    const now = untracked(sprint.read)?.lanes.find((one) => one.lane === lane);
    const id = now?.cards[place];
    if (now === undefined || id === undefined) return;
    const index = now.items.indexOf(id);
    const headings = now.people.map((one) => one.at);
    const heights = withHeadings(untracked(height), PERSON_H, headings);
    void revealItem(found.list, sprint.scroll.trackOf(lane), index, heights, found.viewport, headings.includes(index - 1) ? index - 1 : index);
  };
  // Taller or lower cards move the cards below: the selected one is shown again when the lists have their new heights. The scroll events
  // that the new heights make are the app's own, not the user's (`scroll-track.ts`).
  let before = untracked(height);
  effect(() => {
    const now = height();
    if (now === before) return;
    before = now;
    untracked(() => {
      if (sprint.scroll.userScrolling()) return;
      const done = sprint.scroll.ownScroll();
      void afterFrame()
        .then(() => sprint.revealSelected())
        .then(afterFrame)
        .then(done);
    });
  });
  cleanup(() => {
    sprint.scroll.reveal = () => {};
  });
  return (
    <>
      <Scroll testID="lanes" horizontal class="flex-1" contentClass="flex-row p-3" contentStyle={{ gap: LANE_GAP }}>
        <Each of={sprint.read()?.lanes ?? []} key={(lane) => String(lane.lane)}>
          {(lane) => <Lane lane={lane} sprint={sprint} register={register} />}
        </Each>
      </Scroll>
      <DragGhost sprint={sprint} />
    </>
  );
}

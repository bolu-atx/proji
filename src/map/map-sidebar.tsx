// The sidebar of the Map view (stories 10.1 and 10.3): the rank strip (ready work, bottlenecks and the longest open chain
// of blockers in each epic, all from Rust's `rank.rs`), the epic lanes (a row opens or folds its lane), and the list of
// the issues on the map with their spoken names, so a screen reader has the same facts as the drawing. A row selects its
// issue on the map. `n` and `Shift+N` step through the ready work and the bottlenecks.

import { Scroll, Text, View } from "nsh";
import { Button as BaseButton } from "nsh/base";

import type { Issues } from "../issues/issues-state";
import { SyncPanel } from "../issues/sidebar";
import type { Shortcuts } from "../shortcuts/bind";
import { FocusEnd } from "../ui/focus-end";
import type { MapState } from "./map-state";

function Heading(props: { text: string }) {
  return (
    <Text role="header" accessibilityLevel={2} class="px-2 pb-1 pt-3 text-xs font-medium text-muted-foreground">
      {props.text}
    </Text>
  );
}

/** One row: it selects its issue. */
function Row(props: { testID: string; text: string; spoken?: string; selected: boolean; onPress: () => void }) {
  return (
    <FocusEnd>
      <BaseButton
        testID={props.testID}
        accessibilityLabel={props.spoken ?? props.text}
        accessibilityState={{ selected: props.selected }}
        onPress={props.onPress}
        class="min-h-7 justify-center rounded-md px-2 py-1 focus-visible:outline-2 focus-visible:outline-ring"
        classList={{ "bg-sidebar-accent": props.selected, "hover:bg-sidebar-accent/60": !props.selected }}
      >
        <Text class="truncate text-xs text-sidebar-foreground">
          {props.text}
        </Text>
      </BaseButton>
    </FocusEnd>
  );
}

function None(props: { text: string }) {
  return <Text class="px-2 py-1 text-xs text-muted-foreground">{props.text}</Text>;
}

export function MapSidebar(props: { map: MapState; issues: Issues; shortcuts: Shortcuts }) {
  const map = props.map;
  const read = () => map.read();
  return (
    <View testID="sidebar" class="flex-1">
      <Scroll class="flex-1" contentClass="gap-0.5 p-2">
        <Text role="header" accessibilityLevel={1} class="px-2 pb-1 pt-1 text-[13px] font-semibold text-foreground">
          Map
        </Text>
        <View testID="map-strip" role="group" accessibilityLabel="Rank strip">
          <Heading text="Ready" />
          <If when={(read()?.ready.length ?? 0) > 0} else={<None text={read()?.readyNone ?? ""} />}>
            <Each of={read()?.ready ?? []} key={(item) => item.id}>
              {(item) => <Row testID={`strip:ready:${item().id}`} text={item().text} selected={map.selectedId() === item().id} onPress={() => map.select(item().id)} />}
            </Each>
          </If>
          <Heading text="Bottlenecks" />
          <If when={(read()?.bottlenecks.length ?? 0) > 0} else={<None text={read()?.bottlenecksNone ?? ""} />}>
            <Each of={read()?.bottlenecks ?? []} key={(item) => item.id}>
              {(item) => <Row testID={`strip:bottleneck:${item().id}`} text={item().text} selected={map.selectedId() === item().id} onPress={() => map.select(item().id)} />}
            </Each>
          </If>
          <If when={(read()?.chains.length ?? 0) > 0}>
            <Heading text="Longest blocker chains" />
            <Each of={read()?.chains ?? []} key={(chain) => chain.title}>
              {(chain) => (
                <Row
                  testID={`strip:chain:${chain().title}`}
                  text={`${chain().title}: ${chain().text}`}
                  selected={chain().ids.includes(map.selectedId() ?? "")}
                  onPress={() => map.select(chain().ids[0] ?? null)}
                />
              )}
            </Each>
          </If>
        </View>
        <If when={(read()?.lanes.length ?? 0) > 0}>
          <Heading text="Lanes" />
          <View testID="map-lanes" role="list" accessibilityLabel="Lanes">
            <Each of={read()?.lanes ?? []} key={(lane) => lane.id}>
              {(lane) => (
                <Row
                  testID={`lane:${lane().id}`}
                  text={`${`${lane().key} ${lane().name}`.trim()} · ${lane().doneText}`}
                  spoken={lane().spoken}
                  selected={map.lane() === lane().id}
                  onPress={() => map.toggleLane(lane().id)}
                />
              )}
            </Each>
          </View>
        </If>
        <Heading text="Issues on the map" />
        <View testID="map-nodes" role="list" accessibilityLabel="Issues on the map">
          <Each of={read()?.nodes ?? []} key={(node) => node.id}>
            {(node) => (
              <Row testID={`node:${node().id}`} text={`${node().key} ${node().title}`} spoken={node().spoken} selected={map.selectedId() === node().id} onPress={() => map.select(node().id)} />
            )}
          </Each>
        </View>
      </Scroll>
      <SyncPanel issues={props.issues} shortcuts={props.shortcuts} />
    </View>
  );
}

// The main area of the Map view (story 10.1): the header with the scope, the link switches, zoom and the filter menu,
// the chips of the active filters, Rust's notes (the node limit, a loop of blockers, an issue alone), and then the
// canvas with the card of the selected issue and the button of the layout dialog (story 10.2), or one sentence and one action. Every sentence that depends on data is Rust's.

import { Text, View } from "nsh";

import { FilterChips } from "../issues/filter-chips";
import { FilterMenu } from "../issues/filter-menu";
import type { Issues } from "../issues/issues-state";
import { PullMarker } from "../issues/pull-marker";
import { Loading, Message, Problem, Syncing } from "../issues/states";
import type { Shortcuts } from "../shortcuts/bind";
import { Button } from "../ui/button";
import { IconButton } from "../ui/icon-button";
import type { IconName } from "../ui/icon";
import { MapCanvas } from "./map-canvas";
import { MapLayoutDialog } from "./map-layout-dialog";
import type { MapState, MapSwitch } from "./map-state";

const HEADER_H = 44;

const SWITCHES: readonly { which: MapSwitch; icon: IconName }[] = [
  { which: "blocks", icon: "octagon-x" },
  { which: "parents", icon: "list-tree" },
  { which: "others", icon: "link-2" },
  { which: "closed", icon: "circle-check" },
];

/** The title, the scope, the switches, zoom and the filter menu. Each button runs the action of its key. */
function Header(props: { map: MapState; shortcuts: Shortcuts }) {
  const { map, shortcuts } = props;
  const run = (id: string) => () => shortcuts.run(id);
  return (
    <View testID="view-header" class="shrink-0 flex-row items-center gap-3 border-b border-border px-4" style={{ height: HEADER_H }}>
      <Text testID="view-title" role="header" accessibilityLevel={1} class="text-[13px] font-medium text-foreground">
        {map.read()?.scopeText ?? "Map"}
      </Text>
      <Text testID="view-count" class="text-xs tabular-nums text-muted-foreground">
        {map.read()?.countText ?? ""}
      </Text>
      <View class="flex-1" />
      <Button
        testID="map-scope"
        label={shortcuts.labelOf("map.scope")}
        text={map.choices().scope === "group" ? "Group" : "Project"}
        keys={shortcuts.keyOf("map.scope")}
        variant="ghost"
        onPress={run("map.scope")}
      />
      <View role="group" accessibilityLabel="Links" class="flex-row items-center gap-1">
        <Each of={SWITCHES} key={(one) => one.which}>
          {(one) => (
            <IconButton
              testID={`map-${one().which}`}
              icon={one().icon}
              label={shortcuts.labelOf(`map.${one().which}`)}
              selected={map.choices()[one().which]}
              onPress={run(`map.${one().which}`)}
            />
          )}
        </Each>
      </View>
      <View role="group" accessibilityLabel="Zoom" class="flex-row items-center gap-1">
        <IconButton testID="map-zoom-out" icon="zoom-out" label={shortcuts.labelOf("map.zoom.out")} keys={shortcuts.keyOf("map.zoom.out")} onPress={run("map.zoom.out")} />
        <IconButton testID="map-zoom-in" icon="zoom-in" label={shortcuts.labelOf("map.zoom.in")} keys={shortcuts.keyOf("map.zoom.in")} onPress={run("map.zoom.in")} />
        <Button testID="map-fit" label={shortcuts.labelOf("map.fit")} text="Fit" keys={shortcuts.keyOf("map.fit")} variant="ghost" onPress={run("map.fit")} />
        <Button testID="map-unpin" label={shortcuts.labelOf("map.unpin")} text="Unpin" keys={shortcuts.keyOf("map.unpin")} variant="ghost" disabled={!map.canPin()} onPress={run("map.unpin")} />
        <FilterMenu issues={map} shortcuts={shortcuts} />
      </View>
    </View>
  );
}

/** Rust's notes about the map: the node limit, a loop of blockers, an issue with no links. */
function Notes(props: { map: MapState }) {
  const notes = () => [props.map.read()?.moreText, props.map.read()?.loopText, props.map.read()?.aloneText].filter((text): text is string => typeof text === "string" && text !== "");
  return (
    <If when={notes().length > 0}>
      <View testID="map-notes" class="shrink-0 gap-1 border-b border-border px-4 py-1.5">
        <Each of={notes()} key={(text) => text}>
          {(text) => (
            <Text accessibilityLiveRegion="polite" class="text-xs text-muted-foreground">
              {text()}
            </Text>
          )}
        </Each>
      </View>
    </If>
  );
}

/** The card of the selected issue, and the words of the chosen link: the same facts as the drawing, in words. */
function Card(props: { map: MapState }) {
  const card = () => props.map.focusInfo()?.card ?? null;
  const edgeWords = () => props.map.focusInfo()?.edgeWords ?? null;
  return (
    <View class="absolute bottom-3 left-3 max-w-sm gap-2">
      <If when={edgeWords()}>
        {(words) => (
          <View testID="map-edge" accessibilityLiveRegion="polite" class="rounded-md border border-border bg-popover px-3 py-2 shadow-sm">
            <Text class="text-xs text-popover-foreground">{words()}</Text>
          </View>
        )}
      </If>
      <If when={card()}>
        {(now) => (
          <View testID="map-card" accessible accessibilityLabel={now().spoken} class="gap-1 rounded-md border border-border bg-card px-3 py-2 shadow-sm">
            <Text class="text-[13px] font-medium text-card-foreground">{`${now().key} ${now().title}`}</Text>
            <Each of={now().lines} key={(line) => line}>
              {(line) => <Text class="text-xs text-muted-foreground">{line()}</Text>}
            </Each>
            <If when={now().pulls}>
              {(mark) => (
                <View class="flex-row items-center gap-1">
                  <PullMarker id={now().id} mark={mark()} />
                  <Text class="text-xs text-muted-foreground">{mark().tip}</Text>
                </View>
              )}
            </If>
            <Each of={now().links} key={(line) => line}>
              {(line) => <Text class="text-xs text-foreground">{line()}</Text>}
            </Each>
          </View>
        )}
      </If>
    </View>
  );
}

/** The main area. */
export function MapMain(props: { map: MapState; issues: Issues; shortcuts: Shortcuts }) {
  const { map, issues, shortcuts } = props;
  return (
    <View class="flex-1">
      <Header map={map} shortcuts={shortcuts} />
      <MapLayoutDialog layout={map.layout} />
      <FilterChips issues={map} shortcuts={shortcuts} />
      <Notes map={map} />
      <If when={map.mode() === "map"}>
        <View class="relative flex-1">
          <MapCanvas map={map} />
          {/* The layout dialog's button sits on the canvas, so the header keeps room for its own buttons. */}
          <View class="absolute right-3 top-3 rounded-md border border-border bg-popover shadow-sm">
            <IconButton testID="map-layout-open" icon="sliders-horizontal" label={shortcuts.labelOf("map.layout")} keys={shortcuts.keyOf("map.layout")} side="left" onPress={() => shortcuts.run("map.layout")} />
          </View>
          <Card map={map} />
        </View>
      </If>
      <If when={map.mode() === "loading"}>
        <Loading />
      </If>
      <If when={map.mode() === "syncing"}>
        <Syncing issues={issues} />
      </If>
      <If when={map.mode() === "error"}>
        <Problem issues={issues} shortcuts={shortcuts} />
      </If>
      <If when={map.mode() === "empty"}>
        <Message
          testID="state:empty"
          icon="list-checks"
          text={map.read()?.empty?.text ?? ""}
          button={<Button testID="state:action" label={shortcuts.labelOf("sync.now")} onPress={() => shortcuts.run("sync.now")} />}
        />
      </If>
      <If when={map.mode() === "noMatches"}>
        <Message
          testID="state:empty"
          icon="list-checks"
          text={map.read()?.empty?.text ?? ""}
          button={
            <If when={map.hasFilters()} else={<Button testID="state:action" label={shortcuts.labelOf("map.closed")} onPress={() => shortcuts.run("map.closed")} />}>
              <Button testID="state:action" label={shortcuts.labelOf("list.filter.clear")} onPress={() => shortcuts.run("list.filter.clear")} />
            </If>
          }
        />
      </If>
      <If when={map.mode() === "failed"}>
        <Message
          testID="state:failed"
          icon="triangle-alert"
          text={map.readError() ?? ""}
          button={<Button testID="state:action" label={shortcuts.labelOf("list.reload")} onPress={() => shortcuts.run("list.reload")} />}
        />
      </If>
    </View>
  );
}

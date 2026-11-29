// The probe's header: the two drawing approaches, the zoom, panning and blockers. Each button runs
// the same action as its key, and shows that key.

import { Text, View } from "nsh";

import { goToday, move, pan, setApproach, toggleSelected, toggleApproach, toggleBlockers, zoomBy } from "./actions";
import { hint } from "./keybindings";
import { approach, frame, showBlockers, zoom, type Approach } from "./state";

function ToolButton(props: {
  label: string;
  hint?: string;
  testID: string;
  active?: boolean;
  onPress: () => void;
}) {
  return (
    <View
      class="h-7 flex-row items-center gap-2 rounded-md border border-input px-3"
      classList={{ "bg-accent": props.active === true, "hover:bg-accent/50": props.active !== true }}
      role="button"
      testID={props.testID}
      accessibilityLabel={props.label}
      accessibilityState={{ selected: props.active === true }}
      onPress={props.onPress}
    >
      <Text class="text-xs font-medium text-foreground">{props.label}</Text>
      <If when={props.hint !== undefined}>
        <Text class="text-xs text-muted-foreground">{props.hint ?? ""}</Text>
      </If>
    </View>
  );
}

function ApproachButton(props: { name: Approach; label: string }) {
  return (
    <ToolButton
      label={props.label}
      testID={`view-${props.name}`}
      active={approach() === props.name}
      onPress={() => setApproach(props.name)}
    />
  );
}

/** The toolbar. It is 44 points high, like the app's view header. */
export function Toolbar() {
  return (
    <View class="h-11 flex-row items-center gap-2 border-b border-border px-4">
      <ApproachButton name="views" label="Views" />
      <ApproachButton name="canvas" label="Canvas" />
      <Text class="text-xs text-muted-foreground" testID="approach-hint">
        {hint("view.switch")}
      </Text>
      <View class="w-2" />
      <ToolButton label="Prev" hint={hint("row.previous")} testID="previous-row" onPress={() => move(-1)} />
      <ToolButton label="Next" hint={hint("row.next")} testID="next-row" onPress={() => move(1)} />
      <ToolButton label="Toggle" hint={hint("row.toggle")} testID="toggle-row" onPress={toggleSelected} />
      <View class="w-2" />
      <ToolButton label="Earlier" hint={hint("view.earlier")} testID="earlier" onPress={() => pan(false)} />
      <ToolButton label="Later" hint={hint("view.later")} testID="later" onPress={() => pan(true)} />
      <ToolButton label="Out" hint={hint("view.zoomOut")} testID="zoom-out" onPress={() => zoomBy(false)} />
      <ToolButton label="In" hint={hint("view.zoomIn")} testID="zoom-in" onPress={() => zoomBy(true)} />
      <ToolButton label="Today" hint={hint("view.today")} testID="today" onPress={goToday} />
      <ToolButton
        label="Blockers"
        hint={hint("blockers.toggle")}
        testID="blockers"
        active={showBlockers()}
        onPress={toggleBlockers}
      />
      <View class="flex-1" />
      <ToolButton label="Switch" hint={hint("view.switch")} testID="switch-view" onPress={toggleApproach} />
      <Text class="text-xs text-muted-foreground tabular-nums" testID="zoom-label">{`zoom ${zoom()}`}</Text>
      <Text class="text-xs text-muted-foreground tabular-nums" testID="frame-zoom">{`frame ${frame().zoom}`}</Text>
    </View>
  );
}

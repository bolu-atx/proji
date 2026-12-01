import { View } from "nsh";
import type { RequestUse } from "jira";

import type { Shortcuts } from "../shortcuts/bind";
import type { IconName } from "../ui/icon";
import { RailItem } from "../ui/rail-item";
import { RequestLight } from "../usage/request-light";
import { RAIL_WIDTH } from "./sizes";

/** A view that works, for the rail. Its `actionId` is the action that switches to it (`Cmd+1` to
 * `Cmd+4` in the app's list). The rail shows only the views it is given. */
export interface RailView {
  readonly id: string;
  readonly label: string;
  readonly icon: IconName;
  readonly actionId: string;
}

/** The strip at the left that switches views. Every item runs its action, as its key does. The
 * rail has no views until story 2.5. Its width does not change. */
export function Rail(props: {
  views: readonly RailView[];
  /** Views at the bottom of the rail (Settings). */
  footer?: readonly RailView[];
  /** The request light, below everything (story 6.5). */
  requestUse?: () => RequestUse | null;
  current: () => string | null;
  shortcuts: Shortcuts;
  onFocusIn: () => void;
}) {
  return (
    <View
      testID="rail"
      role="navigation"
      accessibilityLabel="Views"
      onFocusIn={props.onFocusIn}
      class="shrink-0 items-center gap-1 border-r border-sidebar-border bg-sidebar pt-2"
      style={{ width: RAIL_WIDTH }}
    >
      <Each of={props.views} key={(view) => view.id}>
        {(view) => (
          <RailItem
            testID={`rail:${view().id}`}
            icon={view().icon}
            label={view().label}
            keys={props.shortcuts.keyOf(view().actionId)}
            selected={props.current() === view().id}
            onPress={() => props.shortcuts.run(view().actionId)}
          />
        )}
      </Each>
      <View class="flex-1" />
      <View testID="rail-footer" class="items-center gap-1 pb-2">
        <Each of={props.footer ?? []} key={(view) => view.id}>
          {(view) => (
            <RailItem
              testID={`rail:${view().id}`}
              icon={view().icon}
              label={view().label}
              keys={props.shortcuts.keyOf(view().actionId)}
              selected={props.current() === view().id}
              onPress={() => props.shortcuts.run(view().actionId)}
            />
          )}
        </Each>
        <If when={props.requestUse?.()}>{(use) => <RequestLight use={use()} />}</If>
      </View>
    </View>
  );
}

import { View } from "nsh";
import type { JSX } from "nsh/types";

import type { Layout } from "./layout-state";
import type { PaneId } from "./panes";

/** The inside of a pane. It is a stop of the keyboard focus, so that F6 can focus the pane even
 * when it holds nothing that takes focus. It shows the focus with an outline drawn inside its edge.
 * Only `onFocusIn` sets the action context. A click on empty content in it moves the focus here on
 * macOS (`nsh-platform-macos` `input.rs:1891-1909`), as Tab and F6 do. `sidebar` panes use the sidebar's
 * ring. */
export function PaneBody(props: {
  pane: PaneId;
  label: string;
  layout: Layout;
  sidebar?: boolean;
  children?: JSX.Element;
}) {
  return (
    <View
      testID={`pane:${props.pane}:body`}
      role="region"
      accessibilityLabel={props.label}
      focusable
      ref={(node) => props.layout.setRef(props.pane, node)}
      onFocusIn={() => props.layout.paneFocused(props.pane)}
      class={`flex-1 -outline-offset-2 focus-visible:outline-2 ${props.sidebar ? "focus-visible:outline-sidebar-ring" : "focus-visible:outline-ring"}`}
    >
      {props.children}
    </View>
  );
}

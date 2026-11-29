import { ResizablePanel, ResizablePanelGroup } from "nsh/base";
import type { JSX } from "nsh/types";

/** Panes side by side. A person resizes them by dragging the divider between two of them. The
 * divider is a 1 point line, in `input` while hovered and `ring` while dragged, and has the
 * accessible name "Resize panes" (NSH 0.7.2 has one label for all handles of a group, `nsh-base` `resizable/panel.rs:56`, `176`). `onWidth` hears the group's width when it changes. The keyboard
 * does not move a divider (NSH 0.7.2): the app's actions set a `Pane`'s `size`. */
export function PaneGroup(props: { onWidth: (width: number) => void; children?: JSX.Element }) {
  return (
    <ResizablePanelGroup
      class="flex-1"
      handleClass="bg-border group-hover:bg-input group-active:bg-ring"
      handleAccessibilityLabel="Resize panes"
      onLayout={(e) => props.onWidth(e.bounds.size.width)}
    >
      {props.children}
    </ResizablePanelGroup>
  );
}

/** One pane of a `PaneGroup`, a direct child of it. `size` is the width it wants; without one it
 * takes the rest. A `fixed` pane keeps its width when the window grows. `onResize` hears the width
 * a drag gave it. */
export function Pane(props: {
  testID: string;
  size?: number;
  minSize: number;
  maxSize?: number;
  fixed?: boolean;
  visible?: boolean;
  onResize?: (size: number) => void;
  class?: string;
  children?: JSX.Element;
}) {
  return (
    <ResizablePanel
      testID={props.testID}
      size={props.size}
      minSize={props.minSize}
      maxSize={props.maxSize}
      fixed={props.fixed}
      visible={props.visible}
      class={props.class}
      onResize={(e) => props.onResize?.(e.size)}
    >
      {props.children}
    </ResizablePanel>
  );
}

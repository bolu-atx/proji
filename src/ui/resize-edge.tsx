import { signal, View } from "nsh";
import type { StyleProp, ViewStyle } from "nsh/types";

/** The edge of one column or lane that a person drags to change its width. It is a band 8 points
 * wide with a 1 point line in it, drawn like the dividers of `PaneGroup`: `border`, `input` while
 * the pointer is over it and `ring` while it is dragged. The caller places it (`style`: `left` or
 * `right`, and `position: absolute`). A drag gives `onWidth` the width the drag started with, plus
 * how far the pointer moved: the caller keeps it inside its limits. A double click calls `onReset`.
 * The keyboard does not move it: the app's actions set the width too (docs/shortcuts.md). */
export function ResizeEdge(props: {
  testID: string;
  /** What screen readers say: what the edge resizes. */
  label: string;
  /** The width now. */
  width: () => number;
  onWidth: (width: number) => void;
  onReset: () => void;
  style?: StyleProp<ViewStyle>;
}) {
  const dragging = signal(false);
  let x0 = 0;
  let w0 = 0;
  return (
    <View
      testID={props.testID}
      role="adjustable"
      accessibilityLabel={props.label}
      class="group absolute inset-y-0 w-2 items-center"
      style={[{ cursor: "col-resize" }, props.style]}
      onPress={(e) => {
        if (e.clickCount === 2) props.onReset();
      }}
      onStartShouldSetResponder={() => true}
      onResponderGrant={(e) => {
        x0 = e.pageX;
        w0 = props.width();
        dragging.set(true);
        return true;
      }}
      onResponderMove={(e) => props.onWidth(w0 + e.pageX - x0)}
      onResponderRelease={() => dragging.set(false)}
      onResponderTerminate={() => dragging.set(false)}
      onResponderTerminationRequest={() => false}
    >
      <View class="h-full w-px bg-border group-hover:bg-input" classList={{ "bg-ring": dragging() }} />
    </View>
  );
}

import { View } from "nsh";
import { TitleBar } from "nsh/base";
import type { JSX } from "nsh/types";

/** The top row of a window with a hidden system title bar. A press and drag on it moves the window.
 * NSH leaves room for the macOS window buttons with the left padding of `TitleBar`. So never put a
 * padding class on it: that replaces the room, and the content covers the window buttons. Our own
 * padding is on the view inside. A press on that view or on plain text still moves the window. Controls in it keep their presses. */
export function AppTitleBar(props: { children?: JSX.Element }) {
  return (
    <TitleBar testID="title-bar" class="h-9 items-center border-b border-border bg-background">
      <View class="min-w-0 flex-1 flex-row items-center gap-2 px-2">{props.children}</View>
    </TitleBar>
  );
}

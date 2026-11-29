import { TitleBar } from "nsh/base";
import type { JSX } from "nsh/types";

/** The top row of a window with a hidden system title bar. A press and drag on it moves the window.
 * NSH leaves room for the macOS window buttons at its left. Controls in it keep their presses. */
export function AppTitleBar(props: { children?: JSX.Element }) {
  return (
    <TitleBar testID="title-bar" class="h-9 items-center gap-2 border-b border-border bg-background px-2">
      {props.children}
    </TitleBar>
  );
}

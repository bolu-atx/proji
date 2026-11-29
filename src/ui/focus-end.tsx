import { View } from "nsh";
import type { JSX } from "nsh/types";

import { controlFocused } from "../shortcuts/focus";

/** Wraps a control that can take the focus. A `Button` has no `onFocus`, so the control sits in a
 * view that hears the focus come in (docs/nsh.md, story 1.3). This is the one place where a shared
 * control ends an open sequence (docs/shortcuts.md, "Sequences"). */
export function FocusEnd(props: { children?: JSX.Element }) {
  return <View onFocusIn={controlFocused}>{props.children}</View>;
}

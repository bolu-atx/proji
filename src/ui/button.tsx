import { Text } from "nsh";
import { Button as BaseButton } from "nsh/base";
import type { ViewRef } from "nsh/types";

import { keyDescription } from "../shortcuts/labels";
import { ActionTooltip } from "./action-tooltip";
import { FocusEnd } from "./focus-end";
import { Icon, type IconName } from "./icon";
import { forwardRef } from "./forward-ref";

/** How a button looks. Use at most one `primary` in an area. */
export type ButtonVariant = "primary" | "outline" | "ghost" | "destructive";

// Class names are written out so that `nsh build` can check them. There is no
// `destructive-foreground` token, so the destructive button is tinted, not filled.
const LOOK: Record<ButtonVariant, { box: string; text: string }> = {
  primary: { box: "bg-primary hover:bg-primary/90", text: "text-primary-foreground" },
  outline: { box: "border border-input bg-background hover:bg-accent", text: "text-foreground" },
  ghost: { box: "hover:bg-accent", text: "text-foreground" },
  destructive: { box: "bg-destructive/10 hover:bg-destructive/20", text: "text-destructive" },
};

/** A text button, 28 points high. A press, Space and Return run `onPress`. It shows the keyboard
 * focus with an outline. `text` shows in place of `label` where there is little room: it must be a word of
 * `label`, which stays the accessible name and the tooltip. `keys` (the action's key, from `Shortcuts.keyOf`) adds a tooltip with the label
 * and the shortcut. */
export function Button(props: {
  label: string;
  text?: string;
  onPress: () => void;
  variant?: ButtonVariant;
  icon?: IconName;
  keys?: string;
  disabled?: boolean;
  testID?: string;
  ref?: ViewRef | ((node: ViewRef) => void);
}) {
  const look = () => LOOK[props.variant ?? "outline"];
  return (
    <FocusEnd>
      <BaseButton
        testID={props.testID}
        ref={forwardRef(props)}
        accessibilityLabel={props.text === undefined ? undefined : props.label}
        disabled={props.disabled}
        onPress={props.onPress}
        accessibilityHint={props.keys === undefined ? undefined : `Shortcut ${keyDescription(props.keys)}`}
        tooltip={props.keys === undefined ? undefined : <ActionTooltip label={props.label} keys={props.keys} testID={props.testID === undefined ? undefined : `${props.testID}:tooltip`} />}
        class={`h-7 flex-row items-center justify-center gap-2 rounded-md px-3 focus-visible:outline-2 focus-visible:outline-ring disabled:opacity-50 ${look().box}`}
      >
        <If when={props.icon}>{(name) => <Icon name={name()} tone={props.variant === "primary" ? "primary" : props.variant === "destructive" ? "destructive" : "foreground"} />}</If>
        <Text class={`text-xs font-medium ${look().text}`}>{props.text ?? props.label}</Text>
      </BaseButton>
    </FocusEnd>
  );
}

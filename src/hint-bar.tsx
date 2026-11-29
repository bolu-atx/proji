import { signal, Text, View } from "nsh";
import { Button } from "nsh/base";

import { hintBarHidden } from "./hint-bar-state";
import type { Shortcuts } from "./shortcuts/bind";
import { keyDescription } from "./shortcuts/labels";
import { ActionTooltip } from "./ui/action-tooltip";
import { Kbd } from "./ui/kbd";

/** The most hints the bar shows. */
const MAX_HINTS = 5;

/** What the hint bar's `?` shows and runs: an action that opens the shortcut help. The app layout
 * gives it, with the action's own label and its first key; a window without the help leaves it out. */
export interface HelpHint {
  /** The action's ID: its hint is not one of the bar's five, so it does not show twice. */
  readonly id: string;
  readonly label: string;
  /** Its key, from `Shortcuts.keyOf`, or `undefined` when it has none. */
  readonly keys: string | undefined;
  readonly onPress: () => void;
}

/** One hint: the keys, then the action's name. A click runs the action. The name is the
 * accessible name, and the keys are in the hint text for screen readers (a `Button` has no
 * description). `keys` is absent only for an action with no key: then no key box shows. */
function HintButton(props: { testID: string; label: string; keys: string | undefined; onPress: () => void }) {
  return (
    <Button
      testID={props.testID}
      accessibilityLabel={props.label}
      accessibilityHint={props.keys === undefined ? undefined : `Shortcut ${keyDescription(props.keys)}`}
      onPress={props.onPress}
      class="h-7 flex-row items-center gap-2 rounded-md px-1 hover:bg-accent focus-visible:outline-2 focus-visible:outline-ring"
    >
      <If when={props.keys}>{(keys) => <Kbd keys={keys()} />}</If>
      <Text class="text-xs text-muted-foreground">{props.label}</Text>
    </Button>
  );
}

/** A hint in a row that wraps (the hints and the next keys of a sequence). A hint that does not fit wraps to a second line, which the row
 * clips. The row hides it then, so it cannot take the focus. Its text is never cut short. */
function WrappingHint(props: { testID: string; label: string; keys: string; onPress: () => void }) {
  const fits = signal(true);
  return (
    <View onLayout={(e) => fits.set(e.bounds.origin.y < 1)} style={{ visibility: fits() ? "visible" : "hidden" }}>
      <HintButton testID={props.testID} label={props.label} keys={props.keys} onPress={props.onPress} />
    </View>
  );
}

/** The `?` at the right end of the bar: the key from the action list, and the action's name as its
 * accessible name and in its tooltip. It is narrow on purpose (only the key box), so that the five
 * hints of the pane keep their room. A window without the help action gives no `help`, so the bar
 * has no `?`; a help action with no key shows its name instead. */
function HelpButton(props: { hint: HelpHint }) {
  return (
    <View class="shrink-0 pl-2">
      <Button
        testID="hint:help"
        accessibilityLabel={props.hint.label}
        accessibilityHint={props.hint.keys === undefined ? undefined : `Shortcut ${keyDescription(props.hint.keys)}`}
        tooltip={<ActionTooltip label={props.hint.label} keys={props.hint.keys} testID="hint:help:tooltip" />}
        onPress={props.hint.onPress}
        class="h-7 flex-row items-center rounded-md px-1 hover:bg-accent focus-visible:outline-2 focus-visible:outline-ring"
      >
        <If when={props.hint.keys} else={<Text class="px-1 text-xs text-muted-foreground">{props.hint.label}</Text>}>
          {(keys) => <Kbd keys={keys()} />}
        </If>
      </Button>
    </View>
  );
}

/** The bar at the bottom of the window. It shows the actions that can run in the focused pane, and
 * the next keys while a sequence is open (even if the bar is hidden). The `?` at its right end
 * opens the shortcut help, as docs/shortcuts.md, "Hints" says. */
export function HintBar(props: { shortcuts: Shortcuts; help?: HelpHint }) {
  /** The bar's five hints, without the help action: that one is the `?` at the right end. */
  const hints = () => props.shortcuts.hints().filter((hint) => hint.action.id !== props.help?.id);
  return (
    <If when={props.shortcuts.pending() !== null || !hintBarHidden()}>
      {() => (
        <View testID="hint-bar" class="h-7 flex-row items-center border-t border-border bg-background px-4">
          <If
            when={props.shortcuts.pending()}
            else={
              <View testID="hints" class="h-7 flex-1 flex-row flex-wrap items-center gap-x-4 overflow-hidden">
                <Each of={hints().slice(0, MAX_HINTS)} key={(hint) => hint.action.id}>
                  {(hint) => (
                    <WrappingHint
                      testID={`hint:${hint().action.id}`}
                      label={hint().action.label}
                      keys={hint().key}
                      onPress={() => props.shortcuts.run(hint().action.id)}
                    />
                  )}
                </Each>
              </View>
            }
          >
            {(pending) => (
              <View testID="sequence-hints" class="h-7 flex-1 flex-row items-center gap-4">
                <Kbd keys={pending().first} />
                <View testID="next-keys" class="h-7 flex-1 flex-row flex-wrap items-center gap-x-4 overflow-hidden">
                  <Each of={pending().next.filter((n) => n.action.enabled?.() ?? true)} key={(n) => n.keystroke}>
                    {(next) => (
                      <WrappingHint
                        testID={`next:${next().keystroke}`}
                        label={next().action.label}
                        keys={next().keystroke}
                        onPress={() => props.shortcuts.run(next().action.id)}
                      />
                    )}
                  </Each>
                </View>
              </View>
            )}
          </If>
          <If when={props.help}>{(help) => <HelpButton hint={help()} />}</If>
        </View>
      )}
    </If>
  );
}

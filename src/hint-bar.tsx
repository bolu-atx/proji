import { signal, Text, View } from "nsh";
import { Button } from "nsh/base";

import { hintBarHidden } from "./hint-bar-state";
import type { Shortcuts } from "./shortcuts/bind";
import { keyDescription } from "./shortcuts/labels";
import { Kbd } from "./ui/kbd";

/** The most hints the bar shows. */
const MAX_HINTS = 5;

/** One hint: the keys, then the action's name. A click runs the action. The name is the
 * accessible name, and the keys are in the hint text for screen readers (a `Button` has no
 * description). */
function HintButton(props: { testID: string; label: string; keys: string; onPress: () => void }) {
  return (
    <Button
      testID={props.testID}
      accessibilityLabel={props.label}
      accessibilityHint={`Shortcut ${keyDescription(props.keys)}`}
      onPress={props.onPress}
      class="h-7 flex-row items-center gap-2 rounded-md px-1 hover:bg-accent focus-visible:outline-2 focus-visible:outline-ring"
    >
      <Kbd keys={props.keys} />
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

/** The bar at the bottom of the window. It shows the actions that can run in the focused pane, and
 * the next keys while a sequence is open (even if the bar is hidden). */
export function HintBar(props: { shortcuts: Shortcuts }) {
  return (
    <If when={props.shortcuts.pending() !== null || !hintBarHidden()}>
      {() => (
        <View testID="hint-bar" class="h-7 flex-row items-center border-t border-border bg-background px-4">
          <If
            when={props.shortcuts.pending()}
            else={
              <View testID="hints" class="h-7 flex-1 flex-row flex-wrap items-center gap-x-4 overflow-hidden">
                <Each of={props.shortcuts.hints().slice(0, MAX_HINTS)} key={(hint) => hint.action.id}>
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
        </View>
      )}
    </If>
  );
}

import { Text, View } from "nsh";
import { Button as BaseButton } from "nsh/base";

import type { Shortcuts } from "../shortcuts/bind";
import { Button } from "../ui/button";
import { FocusEnd } from "../ui/focus-end";
import { Icon } from "../ui/icon";
import type { FilterHost } from "./filter-host";

/** The row above the list with each active filter: its text (Rust's), a button that removes it,
 * and "Clear filters". It shows only while a filter is on. A value that no issue has any more
 * says so in its text. The remove button's name says what it removes. */
export function FilterChips(props: { issues: FilterHost; shortcuts: Shortcuts }) {
  const chips = () => props.issues.filterInfo()?.chips ?? [];
  return (
    <If when={chips().length > 0}>
      <View testID="filter-chips" role="group" accessibilityLabel="Active filters" class="shrink-0 flex-row flex-wrap items-center gap-2 border-b border-border px-4 py-2">
        <Each of={chips()} key={(chip) => `${chip.kind}\u0000${chip.id}`}>
          {(chip) => (
            <FocusEnd>
              <BaseButton
                testID={`chip:${chip().kind}:${chip().id}`}
                accessibilityLabel={chip().name}
                onPress={() => props.issues.filter.controls.remove(chip().kind, chip().id)}
                class="h-6 flex-row items-center gap-1.5 rounded-md border border-input bg-background px-2 hover:bg-accent focus-visible:outline-2 focus-visible:outline-ring"
              >
                <Text class="text-xs text-foreground">{chip().text}</Text>
                <Icon name="x" tone="muted" small />
              </BaseButton>
            </FocusEnd>
          )}
        </Each>
        <Button testID="filter-clear" label={props.shortcuts.labelOf("list.filter.clear")} variant="ghost" onPress={() => props.shortcuts.run("list.filter.clear")} />
      </View>
    </If>
  );
}

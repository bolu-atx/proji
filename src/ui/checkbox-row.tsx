import { Text, View } from "nsh";
import { Checkbox } from "nsh/base";

import { FocusEnd } from "./focus-end";
import { Icon } from "./icon";

/** A checkbox with its label on the right. The label wraps. A press, Space and Return flip it. The
 * caller owns `checked`. */
export function CheckboxRow(props: { testID: string; label: string; checked: boolean; onChange: (checked: boolean) => void }) {
  return (
    <FocusEnd>
      <Checkbox
        testID={props.testID}
        checked={props.checked}
        accessibilityLabel={props.label}
        onChange={(event) => props.onChange(event.checked)}
        indicatorClass="mt-0.5 size-4 items-center justify-center rounded border border-input bg-background checked:border-primary checked:bg-primary"
        indicator={
          <If when={props.checked}>
            <Icon name="check" tone="primary" small />
          </If>
        }
        class="flex-row items-start gap-2 rounded-sm focus-visible:outline-2 focus-visible:outline-ring"
      >
        <View class="flex-1">
          <Text class="text-[13px] leading-5 text-foreground">{props.label}</Text>
        </View>
      </Checkbox>
    </FocusEnd>
  );
}

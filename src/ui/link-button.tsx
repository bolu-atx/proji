import { Text, View } from "nsh";
import { Button as BaseButton } from "nsh/base";

import { FocusEnd } from "./focus-end";
import { Icon } from "./icon";

/** A link that opens outside the app, with the address under it, so that a person can read it and
 * copy it if the browser does not open. It is a button for the keyboard (Tab, then Space or Return)
 * and says "link" to screen readers. `onPress` decides what opens: the caller checks the address. */
export function LinkButton(props: { testID: string; label: string; url: string; onPress: () => void }) {
  return (
    <View class="items-start gap-0.5">
      <FocusEnd>
        <BaseButton
          testID={props.testID}
          role="link"
          accessibilityLabel={`${props.label}. Opens in your browser.`}
          onPress={props.onPress}
          class="h-6 flex-row items-center gap-1.5 rounded-sm focus-visible:outline-2 focus-visible:outline-ring"
        >
          <Text class="text-[13px] font-medium text-primary underline">{props.label}</Text>
          <Icon name="external-link" tone="muted" small />
        </BaseButton>
      </FocusEnd>
      <Text testID={`${props.testID}-url`} class="text-[11px] leading-4 text-muted-foreground">{props.url}</Text>
    </View>
  );
}

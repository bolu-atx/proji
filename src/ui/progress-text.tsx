import { Text, View } from "nsh";

import { Icon } from "./icon";

/** "Something is running": an icon and one line. It is a live region, so a screen reader reads it
 * when it appears. There is no spinner animation: the icon is still. */
export function ProgressText(props: { testID: string; text: string }) {
  return (
    <View testID={props.testID} role="group" accessibilityLabel={props.text} accessibilityLiveRegion="polite" class="flex-row items-center gap-2">
      <Icon name="loader-circle" tone="muted" />
      <Text class="flex-1 text-[13px] leading-5 text-muted-foreground">{props.text}</Text>
    </View>
  );
}

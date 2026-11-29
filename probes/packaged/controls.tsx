import { Text, View, type JSX } from "nsh";
import { Button } from "nsh/base";

/** A labelled group of controls. */
export function Section(props: { title: string; children?: JSX.Element }) {
  return (
    <View class="gap-2 border-b border-border px-4 py-3">
      <Text class="text-[13px] font-medium text-foreground">{props.title}</Text>
      {props.children}
    </View>
  );
}

/** A text button. `onFocus` lets the shortcut code end a sequence. A button
 * has no `onFocus` prop, so the view around it reports the focus coming in. */
export function ProbeButton(props: {
  testID: string;
  label: string;
  disabled?: boolean;
  onPress: () => void;
  onFocus?: () => void;
}) {
  return (
    <View onFocusIn={props.onFocus}>
      <Button
        testID={props.testID}
        disabled={props.disabled}
        onPress={props.onPress}
        class="rounded-md border border-input bg-secondary px-3 py-1.5 hover:bg-accent focus-visible:outline-2 focus-visible:outline-ring disabled:opacity-50"
      >
        <Text class="text-xs font-medium text-secondary-foreground">{props.label}</Text>
      </Button>
    </View>
  );
}

/** One line of text with a fixed label. */
export function Line(props: { label: string; testID: string; value: () => string }) {
  return (
    <View class="flex-row gap-2">
      <Text class="w-28 text-xs text-muted-foreground">{props.label}</Text>
      <Text testID={props.testID} class="flex-1 text-xs text-foreground">
        {props.value()}
      </Text>
    </View>
  );
}

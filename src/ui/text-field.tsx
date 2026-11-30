import { signal, Text, View } from "nsh";
import { Input } from "nsh/base";
import type { InputRef, ViewRef } from "nsh/types";

import { FocusEnd } from "./focus-end";
import { Icon } from "./icon";
import { forwardRef } from "./forward-ref";

/** A labelled text field with help text and an error line, 32 points high. The error is linked to
 * the field for screen readers (the field reads it after its name, else the help text), and it has
 * an icon, so color is not the only sign. Return reports `onSubmit`. `masked` hides what is typed
 * (an `NSSecureTextField` on macOS: `nsh-platform-macos` `text_input.rs`); it also turns off
 * autofill, autocorrection and capital letters, which every field here has off anyway.
 *
 * The caller owns the value (a signal) and passes it in `value`. A masked field must never be
 * given a value that it did not get from the person, and its signal must be cleared as soon as
 * the text is handed to Rust. */
export function TextField(props: {
  testID: string;
  label: string;
  value: string;
  onChange: (value: string) => void;
  onSubmit?: () => void;
  help?: string | null;
  error?: string | null;
  placeholder?: string;
  masked?: boolean;
  autoFocus?: boolean;
  ref?: (node: InputRef) => void;
}) {
  const helpRef = signal<ViewRef | null>(null);
  const errorRef = signal<ViewRef | null>(null);
  return (
    <View class="gap-1">
      <Text class="text-xs font-medium text-foreground">{props.label}</Text>
      <FocusEnd>
        <Input
          testID={props.testID}
          ref={forwardRef(props)}
          value={props.value}
          placeholder={props.placeholder}
          masked={props.masked}
          autoFocus={props.autoFocus}
          autoCapitalize="none"
          autoCorrect={false}
          autoComplete="off"
          submitBehavior="submit"
          accessibilityLabel={props.label}
          accessibilityDescribedBy={props.error ? errorRef() : helpRef()}
          onChange={(event) => props.onChange(event.value)}
          onSubmit={() => props.onSubmit?.()}
          class="h-8 rounded-md border border-input bg-background px-2.5 text-[13px] text-foreground placeholder:text-muted-foreground focus-visible:outline-2 focus-visible:outline-ring"
        />
      </FocusEnd>
      <If when={props.help}>
        {(text) => (
          <View ref={(node: ViewRef) => helpRef.set(node)}>
            <Text testID={`${props.testID}-help`} class="text-xs leading-4 text-muted-foreground">{text()}</Text>
          </View>
        )}
      </If>
      <If when={props.error}>
        {(text) => (
          <View ref={(node: ViewRef) => errorRef.set(node)} class="flex-row items-start gap-1.5">
            <View class="pt-px">
              <Icon name="circle-x" tone="destructive" small />
            </View>
            <Text testID={`${props.testID}-error`} class="flex-1 text-xs leading-4 text-destructive">{text()}</Text>
          </View>
        )}
      </If>
    </View>
  );
}

import { Text, View } from "nsh";

import { Button } from "../ui/button";
import { Icon } from "../ui/icon";
import { Notes, Heading } from "./parts";
import type { Onboarding } from "./state";

/** The last screen: "You're ready", with what was saved and where. In a test run it says that
 * nothing was saved. The button tells the app (`onDone`), which starts the first sync. */
export function DoneStep(props: { onboarding: Onboarding }) {
  const state = props.onboarding;
  return (
    <View class="gap-5">
      <View class="gap-3">
        <View class="size-9 items-center justify-center rounded-lg bg-secondary">
          <Icon name={state.saved()?.saved ? "circle-check" : "circle-minus"} tone={state.saved()?.saved ? "success" : "muted"} />
        </View>
        <Heading title={state.saved()?.title ?? ""} lead={state.saved()?.summary ?? null} />
      </View>
      <View testID="onboarding-saved" class="gap-3">
        <Each of={state.saved()?.files ?? []} key={(file) => file.name}>
          {(file) => (
            <View class="gap-0.5 border-t border-border pt-3">
              <View class="flex-row items-center justify-between gap-2">
                <Text class="text-[13px] font-medium leading-5 text-foreground">{file().name}</Text>
                <Text class="text-xs leading-4 text-muted-foreground">{file().action}</Text>
              </View>
              <Text class="text-xs leading-4 text-muted-foreground">{file().path}</Text>
              <Text class="text-xs leading-4 text-foreground">{file().note}</Text>
            </View>
          )}
        </Each>
      </View>
      <Notes testID="onboarding-done-notes" items={state.saved()?.notes ?? []} />
      <View class="flex-row justify-end">
        <Button
          testID="onboarding-finish"
          label={state.saved()?.saved ? "Open proji" : "Close"}
          variant="primary"
          onPress={() => state.finish()}
          ref={(node) => setTimeout(() => node.focus(), 0)}
        />
      </View>
    </View>
  );
}

import { Scroll, Text, View } from "nsh";

import type { Shortcuts } from "../shortcuts/bind";
import { Button } from "../ui/button";
import { Icon } from "../ui/icon";
import { SetupReport } from "./setup-report";
import type { SetupCheck } from "./setup-state";

// Texts that do not depend on the result. Every text about the result is Rust's.
const CHECKING = "Checking the Jira setup…";
const NOT_FINISHED = "The setup check could not finish.";

/** What a screen reader hears when the status changes: the same words as the screen. While a check
 * runs it hears "checking", then the new summary. */
function spoken(check: SetupCheck): string {
  if (check.checking()) return CHECKING;
  const failure = check.failure();
  if (failure !== null) return `${NOT_FINISHED} ${failure.message}`;
  return check.report()?.summary ?? CHECKING;
}

/** The status line. It is a live region, so a screen reader reads each change. A non-text view with
 * a label is what NSH announces (`nsh-platform-macos` `access.rs`, the label-change branch). */
function Status(props: { check: SetupCheck }) {
  return (
    <View
      testID="setup-status"
      role="group"
      accessibilityLabel={spoken(props.check)}
      accessibilityLiveRegion="polite"
      class="gap-1"
    >
      <If
        when={props.check.failure()}
        else={
          <If
            when={props.check.report()}
            else={
              <View class="flex-row items-start gap-2">
                <View class="pt-0.5">
                  <Icon name="loader-circle" tone="muted" />
                </View>
                <Text testID="setup-summary" class="flex-1 text-[13px] font-medium leading-5 text-foreground">
                  {CHECKING}
                </Text>
              </View>
            }
          >
            {(report) => (
              <View class="gap-1">
                <View class="flex-row items-start gap-2">
                  <View class="pt-0.5">
                    <Icon name={report().ok ? "circle-check" : "circle-x"} tone={report().ok ? "success" : "destructive"} />
                  </View>
                  <Text testID="setup-summary" class="flex-1 text-[13px] font-medium leading-5 text-foreground">
                    {report().summary}
                  </Text>
                </View>
                <If when={props.check.checking()}>
                  <View testID="setup-rechecking" class="flex-row items-start gap-2">
                    <View class="pt-0.5">
                      <Icon name="loader-circle" tone="muted" />
                    </View>
                    <Text class="flex-1 text-xs leading-5 text-muted-foreground">{CHECKING}</Text>
                  </View>
                </If>
              </View>
            )}
          </If>
        }
      >
        {(failure) => (
          <View class="flex-row items-start gap-2">
            <View class="pt-0.5">
              <Icon name="circle-x" tone="destructive" />
            </View>
            <View class="flex-1 gap-1">
              <Text testID="setup-summary" class="text-[13px] font-medium leading-5 text-foreground">{NOT_FINISHED}</Text>
              <Text testID="setup-failure" class="text-[13px] leading-5 text-foreground">{failure().message}</Text>
            </View>
          </View>
        )}
      </If>
    </View>
  );
}

/** The main area while no view works: the result of the Jira setup check. `again` adds "Set up again"
 * (the window can open onboarding). It scrolls inside the main
 * area. The scroll view takes the keyboard focus (Tab, or a click), and then the arrows, Page Up,
 * Page Down, Home and End scroll it (`nsh-platform-macos` `input.rs`, `key`). A recheck does not
 * move the focus. */
export function SetupScreen(props: { check: SetupCheck; shortcuts: Shortcuts; again?: boolean }) {
  return (
    <Scroll
      testID="setup-screen"
      role="region"
      accessibilityLabel="Jira setup"
      focusable
      class="flex-1 -outline-offset-2 focus-visible:outline-2 focus-visible:outline-ring"
      contentClass="max-w-xl gap-4 p-4"
    >
      <Status check={props.check} />
      <View class="flex-row gap-2">
        <Button
          testID="setup-check"
          label={props.shortcuts.labelOf("setup.check")}
          variant="outline"
          disabled={props.check.checking()}
          onPress={() => props.shortcuts.run("setup.check")}
        />
        <If when={props.again === true}>
          <Button
            testID="setup-again"
            label={props.shortcuts.labelOf("setup.again")}
            variant="outline"
            onPress={() => props.shortcuts.run("setup.again")}
          />
        </If>
      </View>
      <If when={props.check.report()}>{(report) => <SetupReport report={report} />}</If>
    </Scroll>
  );
}

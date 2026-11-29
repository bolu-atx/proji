// What the main area shows when there is no list: loading, a first sync, an empty view, a problem.
// Every sentence that depends on data is Rust's. The few static ones do not.

import { Text, View } from "nsh";
import type { JSX } from "nsh/types";

import type { SetupCheck } from "../setup/setup-state";
import type { Shortcuts } from "../shortcuts/bind";
import { Button } from "../ui/button";
import { Icon } from "../ui/icon";
import type { Issues } from "./issues-state";

/** An icon, a sentence, an optional second line and one action. */
export function Message(props: { testID: string; icon: "loader-circle" | "triangle-alert" | "list-checks"; text: string; detail?: string | null; button?: JSX.Element }) {
  return (
    <View testID={props.testID} class="flex-1 items-center justify-center gap-3 p-4">
      <Icon name={props.icon} tone={props.icon === "triangle-alert" ? "warning" : "muted"} />
      <View class="max-w-md items-center gap-1">
        <Text class="text-center text-[13px] leading-5 text-foreground">{props.text}</Text>
        <If when={props.detail}>{(detail) => <Text class="text-center text-xs leading-5 text-muted-foreground">{detail()}</Text>}</If>
      </View>
      {props.button}
    </View>
  );
}

/** The first read has not come yet. */
export function Loading() {
  return <Message testID="state:loading" icon="loader-circle" text="Loading the saved issues…" />;
}

/** The first sync runs and nothing is saved yet. The sentence is Rust's progress text. */
export function Syncing(props: { issues: Issues }) {
  return <Message testID="state:syncing" icon="loader-circle" text={props.issues.status()?.progress?.text ?? props.issues.status()?.summary ?? ""} />;
}

/** No rows, and a problem that is not about the setup (or a setup problem the check cannot show). */
export function Problem(props: { issues: Issues; shortcuts: Shortcuts }) {
  return (
    <Message
      testID="state:error"
      icon="triangle-alert"
      text={props.issues.attention()?.problem.title ?? ""}
      detail={props.issues.attention()?.problem.fix}
      button={<Button testID="state:action" label={props.shortcuts.labelOf("sync.now")} icon="refresh-cw" onPress={() => props.shortcuts.run("sync.now")} />}
    />
  );
}

/** A read failed and nothing is on screen. The sentence is Rust's. */
export function ReadFailed(props: { issues: Issues; shortcuts: Shortcuts }) {
  return (
    <Message
      testID="state:failed"
      icon="triangle-alert"
      text={props.issues.readError() ?? ""}
      button={<Button testID="state:action" label={props.shortcuts.labelOf("list.reload")} onPress={() => props.shortcuts.run("list.reload")} />}
    />
  );
}

/** No row in this view. Rust writes the sentence and chooses the one action. */
export function Empty(props: { issues: Issues; shortcuts: Shortcuts }) {
  const empty = () => props.issues.read()?.empty;
  /** The one action of the empty state: Rust chooses it. */
  const action = () => {
    const wanted = empty()?.action;
    return wanted === "allIssues" ? "view.all" : wanted === "clearFilters" ? "list.filter.clear" : "sync.now";
  };
  return (
    <Message
      testID="state:empty"
      icon="list-checks"
      text={empty()?.text ?? ""}
      button={
        <Button testID="state:action" label={props.shortcuts.labelOf(action())} onPress={() => props.shortcuts.run(action())} />
      }
    />
  );
}

/** The line under a banner about the setup check that a person asked for: Rust's summary, or why the
 * check could not finish. */
function CheckLine(props: { setup: SetupCheck }) {
  const text = () => (props.setup.checking() ? "Checking the Jira setup…" : (props.setup.failure()?.message ?? props.setup.report()?.summary ?? null));
  return <If when={text()}>{(line) => <Text testID="banner:check" class="text-xs leading-4 text-foreground">{line()}</Text>}</If>;
}

/** A problem above saved issues. It never hides them. The setup check button shows for a setup
 * problem, a sync button for any other. The setup check does not start by itself here (the list has
 * no room for its report): the button starts it, and its summary shows in the banner. For a setup problem
 * "Set up again" opens onboarding, if the window can. */
export function Banner(props: { issues: Issues; shortcuts: Shortcuts; setup: SetupCheck; again: boolean }) {
  return (
    <If when={props.issues.mode() === "list" || props.issues.mode() === "empty" ? props.issues.attention() : null}>
      {(attention) => (
        <View testID="banner" role="alert" class="flex-row items-center gap-3 border-b border-border bg-muted px-4 py-2">
          <Icon name="triangle-alert" tone="warning" />
          <View class="flex-1 gap-0.5">
            <Text class="text-[13px] font-medium leading-5 text-foreground">{attention().problem.title}</Text>
            <Text class="text-xs leading-4 text-muted-foreground">{attention().problem.fix}</Text>
            <If when={props.issues.read()?.staleText}>{(text) => <Text class="text-xs leading-4 text-muted-foreground">{text()}</Text>}</If>
            <If when={attention().setup}>
              <CheckLine setup={props.setup} />
            </If>
          </View>
          <Button
            testID="banner:action"
            label={props.shortcuts.labelOf(attention().setup ? "setup.check" : "sync.now")}
            onPress={() => props.shortcuts.run(attention().setup ? "setup.check" : "sync.now")}
          />
          <If when={attention().setup && props.again}>
            <Button
              testID="banner:again"
              label={props.shortcuts.labelOf("setup.again")}
              variant="outline"
              onPress={() => props.shortcuts.run("setup.again")}
            />
          </If>
        </View>
      )}
    </If>
  );
}

/** A failed read above the rows that are still on screen. */
export function ReadError(props: { issues: Issues; shortcuts: Shortcuts }) {
  return (
    <If when={props.issues.mode() === "list" ? props.issues.readError() : null}>
      {(text) => (
        <View testID="read-error" role="alert" class="flex-row items-center gap-3 border-b border-border bg-muted px-4 py-2">
          <Icon name="triangle-alert" tone="warning" />
          <Text class="flex-1 text-[13px] leading-5 text-foreground">{text()}</Text>
          <Button testID="read-error:action" label={props.shortcuts.labelOf("list.reload")} onPress={() => props.shortcuts.run("list.reload")} />
        </View>
      )}
    </If>
  );
}

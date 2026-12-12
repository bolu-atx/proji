// One change, ready to draw, from Rust's `ChangeInfo`: an icon, the state in words, what it asks for, the message of a change that did not work, and the
// buttons "Check again", "Close without checking" and "Dismiss" (the same actions as the action list's). Nothing here is called "Retry". Color is never the only sign.

import { Text, View } from "nsh";
import type { ChangeInfo, StateView } from "jira";

import { Button } from "../ui/button";
import { Icon, type IconName } from "../ui/icon";
import { AnswerLine } from "./answer-line";
import type { Changes } from "./changes-state";

/** The icon of each state. The words come from Rust (`stateText`). */
const ICON: Record<StateView, { name: IconName; tone: "success" | "warning" | "destructive" | "muted" }> = {
  queued: { name: "clock", tone: "muted" },
  saved: { name: "clock", tone: "muted" },
  sending: { name: "loader-circle", tone: "muted" },
  unclear: { name: "circle-question-mark", tone: "warning" },
  done: { name: "circle-check", tone: "success" },
  rejected: { name: "circle-x", tone: "destructive" },
  notSent: { name: "circle-minus", tone: "muted" },
  notMade: { name: "circle-x", tone: "destructive" },
  closedUnknown: { name: "circle-minus", tone: "muted" },
  partial: { name: "triangle-alert", tone: "warning" },
  unreadable: { name: "triangle-alert", tone: "destructive" },
};

/** What a change writes, as a word for a heading. */
const FIELD = { status: "Status", assignee: "Assignee", comment: "Comment", move: "Move", labels: "Labels", parent: "Parent" } as const;

export function ChangeRow(props: { change: ChangeInfo; changes: Changes; /** The issue's key above the row (the list of open changes). */ heading?: string | null }) {
  const change = () => props.change;
  const busy = () => props.changes.busy().includes(change().localId);
  const look = () => ICON[change().state];
  const result = () => props.changes.results()[change().localId] ?? null;
  return (
    <View testID={`change:${change().localId}`} role="group" accessibilityLabel={change().screenName} class="gap-1.5 rounded-md border border-border p-2">
      <If when={props.heading}>{(text) => <Text class="text-xs font-medium tabular-nums text-foreground">{text()}</Text>}</If>
      <View class="flex-row items-start gap-2">
        <View class="pt-0.5">
          <Icon name={look().name} tone={look().tone} small />
        </View>
        <View class="flex-1 gap-0.5">
          <Text class="text-[13px] leading-5 text-foreground">{change().stateText}</Text>
          <Text class="text-xs leading-4 text-muted-foreground">{`${FIELD[change().field]}${change().shownText === null || change().shownText === undefined ? "" : `: ${change().shownText}`}`}</Text>
        </View>
      </View>
      <If when={change().message}>
        {(message) => (
          <View testID={`change:${change().localId}:message`} class="gap-0.5 pl-6">
            <Text class="text-xs font-medium leading-4 text-foreground">{message().title}</Text>
            <Text class="text-xs leading-4 text-muted-foreground">{message().whatToDo}</Text>
          </View>
        )}
      </If>
      <If when={result()}>{(answer) => <AnswerLine testID={`change:${change().localId}:result`} answer={answer()} />}</If>
      <View class="flex-row flex-wrap items-center gap-2 pl-6">
        <If when={change().canCancel}>
          <Button testID={`change:${change().localId}:cancel`} label="Cancel the change" disabled={busy()} onPress={() => props.changes.controls.cancel(change().localId)} />
        </If>
        <If when={change().canCheck}>
          <Button testID={`change:${change().localId}:check`} label="Check again" disabled={busy()} onPress={() => props.changes.controls.check(change().localId)} />
        </If>
        <If when={change().canClose}>
          <Button testID={`change:${change().localId}:close`} label="Close without checking" disabled={busy()} onPress={() => props.changes.controls.askClose(change().localId)} />
        </If>
        <If when={change().message}>
          <Button testID={`change:${change().localId}:dismiss`} label="Dismiss" disabled={busy()} onPress={() => props.changes.controls.dismiss(change().localId)} />
        </If>
      </View>
    </View>
  );
}

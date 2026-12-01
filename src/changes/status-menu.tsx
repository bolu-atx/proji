// The status menu (story 8.1), drawn from Rust's list. A change that cannot be chosen shows Rust's reason. A change that needs Jira is
// offered as "Open in Jira". Loading, a failed read and "not available" are states with words and an icon.

import { computed, Text, View } from "nsh";

import type { Shortcuts } from "../shortcuts/bind";
import { Button } from "../ui/button";
import { ChoiceList, type ChoiceItem } from "../ui/choice-list";
import { AnswerLine, NoteLine } from "./answer-line";
import type { Changes } from "./changes-state";
import { ChangeDialog } from "./dialog";
import { OPEN_AGAIN } from "./menu-context";

export function StatusMenu(props: { changes: Changes; shortcuts: Shortcuts }) {
  const status = props.changes.status;
  const items = computed<ChoiceItem[]>(() =>
    (status.list()?.changes ?? []).map((row) => ({
      id: row.id,
      label: row.reason === null || row.reason === undefined ? row.name : `${row.name}. ${row.reason}`,
      text: row.name,
      detail: row.reason ?? null,
      end: row.openInJira ? "Open in Jira" : row.toName,
      checked: false,
      // A change that proji cannot make and that is not an "Open in Jira" row cannot be chosen. A press while a choice runs does nothing.
      disabled: status.choosing() || status.spent() || (!row.canChoose && !row.openInJira),
    })),
  );
  const title = () => {
    const subject = status.subject();
    return subject === null ? "Change the status" : `Change the status of ${subject.key}`;
  };
  return (
    <ChangeDialog testID="status-menu" note={props.changes.real()?.note} name={title()} title={title()} open={props.changes.menu() === "status"} onCancel={props.changes.controls.escape}>
      <If when={status.phase() === "loading"}>
        <View testID="status-loading" role="group" accessibilityLabel="Loading the changes of status" class="px-3 py-3">
          <Text class="text-[13px] text-muted-foreground">Loading the changes of status…</Text>
        </View>
      </If>
      <If when={status.phase() === "ready"}>
        <ChoiceList
          testID="status-list"
          label="Changes of status"
          items={items()}
          marks="none"
          autoFocus
          empty={status.text() ?? ""}
          footer={status.list()?.changes.length === 0 ? null : status.text()}
          onSelect={(id) => void status.choose(id)}
          onCancel={props.changes.controls.escape}
        />
      </If>
      <If when={status.phase() === "failed" || status.phase() === "unavailable"}>
        <NoteLine testID={status.phase() === "unavailable" ? "status-unavailable" : "status-failed"} text={status.text() ?? ""} />
      </If>
      <If when={status.phase() === "failed"}>
        <View class="flex-row items-center justify-end px-3 pb-2">
          <Button testID="status-reload" label="Read the changes again" onPress={status.reload} />
        </View>
      </If>
      <If when={status.spent() && status.phase() !== "unavailable"}>
        <NoteLine testID="status-open-again" text={OPEN_AGAIN} />
      </If>
      <If when={status.result()}>{(answer) => <AnswerLine testID="status-result" answer={answer()} />}</If>
    </ChangeDialog>
  );
}

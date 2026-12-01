// The "Move to column…" menu of Sprint (story 8.4, point 3): first the other columns, then the
// status changes that Rust allows into the chosen one. Drawn from Rust's lists; nothing is sent
// until the person chooses a change. Loading, a failed read and "not available" are states with
// words and an icon, like the status menu.

import { computed, View } from "nsh";

import type { Shortcuts } from "../shortcuts/bind";
import { AnswerLine, NoteLine } from "../changes/answer-line";
import { ChangeDialog } from "../changes/dialog";
import { OPEN_AGAIN } from "../changes/menu-context";
import { ChoiceList, type ChoiceItem } from "../ui/choice-list";
import { Button } from "../ui/button";
import { IconButton } from "../ui/icon-button";
import { UNREAD_MS } from "../ui/menu-numbers";
import type { Sprint } from "./sprint-state";

export function ColumnMenu(props: { sprint: Sprint; shortcuts: Shortcuts }) {
  const column = () => props.sprint.column;
  const onCancel = () => (column().phase() === "columns" ? column().close() : column().back());
  const lanes = computed<ChoiceItem[]>(() =>
    column()
      .targets()
      .map((target) => ({
        id: String(target.lane),
        // The accessible name says what the row does. A lane's own title is used by the lane behind
        // the menu (its list's label), so the plain title would be ambiguous to a screen reader.
        label: `Move to ${target.title}`,
        text: target.title,
        detail: null,
        checked: false,
      })),
  );
  const changes = computed<ChoiceItem[]>(() =>
    (column().list()?.changes ?? []).map((row) => ({
      id: row.id,
      label: row.reason === null || row.reason === undefined ? row.name : `${row.name}. ${row.reason}`,
      text: row.name,
      detail: row.reason ?? null,
      end: row.openInJira ? "Open in Jira" : row.toName,
      checked: false,
      // A change that proji cannot make and that is not an "Open in Jira" row cannot be chosen. A
      // press while a choice runs stays possible and says that a change is being sent
      // (`column-state.ts`), so the mouse, the keyboard and the palette all get the same words.
      disabled: !row.canChoose && !row.openInJira,
    })),
  );
  const title = () => {
    const subject = column().subject();
    return subject === null ? "Move to column" : `Move ${subject.key} to a column`;
  };
  return (
    <>
      <IconButton
        testID="column-button"
        icon="arrow-right-to-line"
        label={props.shortcuts.labelOf("sprint.column")}
        keys={props.shortcuts.keyOf("sprint.column")}
        disabled={!props.sprint.canColumn()}
        onPress={() => props.shortcuts.run("sprint.column")}
      />
      <ChangeDialog testID="column-menu" note={props.sprint.changes()?.real()?.note} name={title()} title={title()} open={column().subject() !== null} onCancel={onCancel}>
        <If when={column().phase() === "columns"}>
          <ChoiceList
            testID="column-columns"
            label="Columns to move to"
            items={lanes()}
            marks="none"
            numbered
            autoFocus
            empty="There is no other column to move to."
            onSelect={(id) => {
              const next = column().targets().find((target) => String(target.lane) === id);
              if (next !== undefined) column().chooseColumn(next);
            }}
            onCancel={onCancel}
          />
        </If>
        <If when={column().phase() === "loading"}>
          <NoteLine testID="column-loading" text="Loading the changes into this column…" />
        </If>
        <If when={column().phase() === "ready"}>
          <ChoiceList
            testID="column-list"
            label="Changes into this column"
            items={changes()}
            marks="none"
            numbered
            numbersAfter={UNREAD_MS}
            autoFocus
            empty={column().text() ?? ""}
            footer={column().list()?.changes.length === 0 ? null : column().text()}
            onSelect={(id) => void column().choose(id)}
            onCancel={onCancel}
          />
        </If>
        <If when={column().phase() === "failed" || column().phase() === "unavailable"}>
          <NoteLine testID={column().phase() === "unavailable" ? "column-unavailable" : "column-failed"} text={column().text() ?? ""} />
        </If>
        <If when={column().phase() === "failed"}>
          <View class="flex-row items-center justify-end px-3 pb-2">
            <Button testID="column-reload" label="Read the changes again" onPress={column().reload} />
          </View>
        </If>
        <If when={column().spent() && column().phase() !== "unavailable"}>
          <NoteLine testID="column-open-again" text={OPEN_AGAIN} />
        </If>
        <If when={column().result()}>{(answer) => <AnswerLine testID="column-result" answer={answer()} />}</If>
      </ChangeDialog>
    </>
  );
}

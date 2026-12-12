// The parent menu (story 8.12): a search, "No parent" when the issue has one, and the issues one level above it. The parent now has a tick and cannot be
// chosen. The rows, their order and their words are Rust's. While a search loads, no old row shows. A subtask shows Rust's reason and no rows.

import { computed, View } from "nsh";

import { Button } from "../ui/button";
import { ChoiceList, type ChoiceItem } from "../ui/choice-list";
import { AnswerLine, NoteLine } from "./answer-line";
import type { Changes } from "./changes-state";
import { ChangeDialog } from "./dialog";
import { OPEN_AGAIN } from "./menu-context";
import { rowId } from "./parent-state";

export function ParentMenu(props: { changes: Changes }) {
  const menu = props.changes.parent;
  const items = computed<ChoiceItem[]>(() => {
    if (menu.unavailable() || menu.blocked() !== null) return [];
    return menu.rows().map<ChoiceItem>((row) => ({
      id: rowId(row),
      label: row.screenName,
      text: row.key,
      detail: row.summary ?? null,
      end: row.current ? "Parent now" : null,
      checked: row.current,
      disabled: row.current || menu.loading() || menu.choosing() || menu.result() !== null,
    }));
  });
  const title = () => {
    const subject = menu.subject();
    return subject === null ? "Set the parent" : `Set the parent of ${subject.key}`;
  };
  return (
    <ChangeDialog testID="parent-menu" note={props.changes.real()?.note} name={title()} title={title()} open={props.changes.menu() === "parent"} onCancel={props.changes.controls.escape}>
      <If when={menu.unavailable()}>
        <NoteLine testID="parent-unavailable" text={menu.text() ?? ""} />
      </If>
      <If when={menu.blocked()}>{(text) => <NoteLine testID="parent-blocked" text={text()} />}</If>
      <If when={!menu.unavailable() && menu.blocked() === null}>
        <ChoiceList
          testID="parent-list"
          label="Parents"
          items={items()}
          marks="tick"
          searchable
          autoFocus
          query={menu.query()}
          onQuery={menu.setQuery}
          placeholder="Search by key or title"
          empty={menu.loading() ? "" : "No issue one level above this one matches."}
          loading={menu.loading()}
          onSelect={(id) => void menu.choose(id)}
          onCancel={props.changes.controls.escape}
        />
        <If when={menu.more()}>
          <NoteLine testID="parent-more" text="More issues match. Type more to find them." />
        </If>
        <If when={menu.text()}>{(text) => <NoteLine testID="parent-text" text={text()} />}</If>
        <If when={menu.text() !== null && menu.rows().length === 0 && !menu.loading()}>
          <View class="flex-row items-center justify-end gap-2 px-3 pb-2">
            <Button testID="parent-again" label="Read the issues again" onPress={menu.again} />
          </View>
        </If>
      </If>
      <If when={menu.result() !== null && !menu.unavailable()}>
        <NoteLine testID="parent-open-again" text={OPEN_AGAIN} />
      </If>
      <If when={menu.result()}>{(answer) => <AnswerLine testID="parent-result" answer={answer()} />}</If>
    </ChangeDialog>
  );
}

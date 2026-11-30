// The assignee menu (story 8.2): "Assign to me", "Unassign" and a search of people, one page at a time. The labels are Rust's. A person who
// is not active cannot be chosen. While a search loads, no old person shows.

import { computed, Text, View } from "nsh";

import { Button } from "../ui/button";
import { ChoiceList, type ChoiceItem } from "../ui/choice-list";
import { ME, NOBODY } from "./assignee-state";
import { AnswerLine, NoteLine } from "./answer-line";
import type { Changes } from "./changes-state";
import { ChangeDialog } from "./dialog";
import { OPEN_AGAIN } from "./menu-context";

export function AssigneeMenu(props: { changes: Changes }) {
  const menu = props.changes.assignee;
  const items = computed<ChoiceItem[]>(() => {
    if (menu.unavailable()) return [];
    const fixed: ChoiceItem[] = [
      { id: ME, label: "Assign to me", text: "Assign to me", checked: false, disabled: menu.choosing() || menu.result() !== null },
      { id: NOBODY, label: "Unassign", text: "Unassign", checked: false, disabled: menu.choosing() || menu.result() !== null },
    ];
    const people = menu.people().map<ChoiceItem>((person) => ({
      id: `person:${person.accountId}`,
      label: person.selectable ? person.screenName : `${person.screenName}. Not active`,
      text: person.label,
      end: person.selectable ? null : "Not active",
      checked: false,
      disabled: !person.selectable || menu.loading() || menu.choosing() || menu.result() !== null,
    }));
    return [...fixed, ...people];
  });
  const title = () => {
    const subject = menu.subject();
    return subject === null ? "Change the assignee" : `Change the assignee of ${subject.key}`;
  };
  return (
    <ChangeDialog testID="assignee-menu" note={props.changes.real()?.note} name={title()} title={title()} open={props.changes.menu() === "assignee"} onCancel={props.changes.controls.escape}>
      <If when={menu.unavailable()}>
        <NoteLine testID="assignee-unavailable" text={menu.text() ?? ""} />
      </If>
      <If when={!menu.unavailable()}>
        <ChoiceList
          testID="assignee-list"
          label="People"
          items={items()}
          marks="none"
          searchable
          autoFocus
          query={menu.query()}
          onQuery={menu.setQuery}
          placeholder="Search people"
          empty="No person found."
          loading={menu.loading()}
          onSelect={(id) => {
            if (id === ME) void menu.chooseMe();
            else if (id === NOBODY) void menu.chooseNobody();
            else void menu.choosePerson(id.slice("person:".length));
          }}
          onCancel={props.changes.controls.escape}
        />
        <If when={menu.loading()}>
          <View testID="assignee-loading" role="group" accessibilityLabel="Searching people" class="px-3 py-2">
            <Text class="text-xs text-muted-foreground">Searching people…</Text>
          </View>
        </If>
        <If when={menu.text()}>{(text) => <NoteLine testID="assignee-text" text={text()} />}</If>
        <View class="flex-row items-center justify-end gap-2 px-3 pb-2">
          <If when={menu.text() !== null && menu.people().length === 0 && !menu.loading()}>
            <Button testID="assignee-again" label="Search again" onPress={menu.again} />
          </If>
          <If when={menu.hasMore()}>
            <Button testID="assignee-more" label="Show more people" disabled={menu.loading()} onPress={menu.more} />
          </If>
        </View>
      </If>
      <If when={menu.result() !== null && !menu.unavailable()}>
        <NoteLine testID="assignee-open-again" text={OPEN_AGAIN} />
      </If>
      <If when={menu.result()}>{(answer) => <AnswerLine testID="assignee-result" answer={answer()} />}</If>
    </ChangeDialog>
  );
}

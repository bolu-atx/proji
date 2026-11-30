// The label menu (story 8.5): a search, and one row for each label. A checked row is on the issue and choosing it removes that label; another row
// adds it. The rows, their order and their words are Rust's. While a search loads, no old row shows.

import { computed, View } from "nsh";

import { Button } from "../ui/button";
import { ChoiceList, type ChoiceItem } from "../ui/choice-list";
import { AnswerLine, NoteLine } from "./answer-line";
import type { Changes } from "./changes-state";
import { ChangeDialog } from "./dialog";
import { OPEN_AGAIN } from "./menu-context";

export function LabelsMenu(props: { changes: Changes }) {
  const menu = props.changes.labels;
  const items = computed<ChoiceItem[]>(() => {
    if (menu.unavailable()) return [];
    return menu.rows().map<ChoiceItem>((row) => ({
      id: `label:${row.label}`,
      label: row.screenName,
      text: row.label,
      end: row.action,
      checked: row.on,
      disabled: menu.loading() || menu.choosing() || menu.result() !== null,
    }));
  });
  const title = () => {
    const subject = menu.subject();
    return subject === null ? "Change the labels" : `Change the labels of ${subject.key}`;
  };
  return (
    <ChangeDialog testID="labels-menu" note={props.changes.real()?.note} name={title()} title={title()} open={props.changes.menu() === "labels"} onCancel={props.changes.controls.escape}>
      <If when={menu.unavailable()}>
        <NoteLine testID="labels-unavailable" text={menu.text() ?? ""} />
      </If>
      <If when={!menu.unavailable()}>
        <ChoiceList
          testID="labels-list"
          label="Labels"
          items={items()}
          marks="box"
          searchable
          autoFocus
          query={menu.query()}
          onQuery={menu.setQuery}
          placeholder="Search or type a new label"
          empty={menu.loading() ? "" : "No label found."}
          loading={menu.loading()}
          onSelect={(id) => void menu.choose(id.slice("label:".length))}
          onCancel={props.changes.controls.escape}
        />
        <If when={menu.more()}>
          <NoteLine testID="labels-more" text="More labels match. Type more to find them." />
        </If>
        <If when={menu.newProblem()}>{(text) => <NoteLine testID="labels-new-problem" text={text()} />}</If>
        <If when={menu.text()}>{(text) => <NoteLine testID="labels-text" text={text()} />}</If>
        <If when={menu.text() !== null && menu.rows().length === 0 && !menu.loading()}>
          <View class="flex-row items-center justify-end gap-2 px-3 pb-2">
            <Button testID="labels-again" label="Read the labels again" onPress={menu.again} />
          </View>
        </If>
      </If>
      <If when={menu.result() !== null && !menu.unavailable()}>
        <NoteLine testID="labels-open-again" text={OPEN_AGAIN} />
      </If>
      <If when={menu.result()}>{(answer) => <AnswerLine testID="labels-result" answer={answer()} />}</If>
    </ChangeDialog>
  );
}

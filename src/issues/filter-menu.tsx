import { computed, effect, signal, untracked } from "nsh";
import { Text, View } from "nsh";
import type { CommandRef } from "nsh/base";
import type { ChoiceList as Choices, FilterKind } from "jira";

import type { Shortcuts } from "../shortcuts/bind";
import { Button } from "../ui/button";
import { ChoiceList, type ChoiceItem } from "../ui/choice-list";
import { PopupMenu } from "../ui/popup-menu";
import { FILTER_FIELD as FIELD } from "./choices";
import type { FilterHost } from "./filter-host";


/** The filter menu in the view header, in two steps: first the type (status, assignee, label,
 * version, blocked), then its values, with a search, several choices, a count for each and a check box that
 * has a check mark when it is on. `f` opens it.
 *
 * Every word and every list is Rust's: `ViewRead.filters` for the types and `Session.readChoices`
 * for the values (Rust does the search and the cut). A choice is made with a press or Return and
 * the menu stays open. Escape does one thing at a time: it clears the search text, goes back to
 * the types, then closes the menu. While the menu is open the app's keys are off (the layer in
 * `list-filter-state.ts`), so typing `j`, `g` or `f` in the search field only types. */
export function FilterMenu(props: { issues: FilterHost; shortcuts: Shortcuts }) {
  const filter = () => props.issues.filter;
  const step = signal<FilterKind | null>(null); // null: the types
  const query = signal("");
  const list = signal<Choices | null>(null);
  const loading = signal(false);
  const failure = signal<string | null>(null);
  let asked = 0; // only the newest request shows
  let justHandled = false; // one Escape can reach two handlers: it counts once
  let typesRef: CommandRef | undefined;

  const once = () => {
    if (justHandled) return false;
    justHandled = true;
    queueMicrotask(() => {
      justHandled = false;
    });
    return true;
  };

  async function fetch(kind: FilterKind, text: string) {
    const mine = ++asked;
    loading.set(true);
    try {
      const result = await filter().controls.choices(kind, text);
      if (mine !== asked) return;
      list.set(result);
      failure.set(null);
    } catch (error) {
      if (mine === asked) failure.set(error instanceof Error ? error.message : String(error));
    } finally {
      if (mine === asked) loading.set(false);
    }
  }

  function focusTypes() {
    queueMicrotask(() => typesRef?.focus());
  }
  function toTypes() {
    asked++; // a late answer for the old step is dropped
    step.set(null);
    query.set("");
    list.set(null);
    loading.set(false);
    failure.set(null);
    focusTypes();
  }
  function toValues(kind: FilterKind) {
    step.set(kind);
    query.set("");
    list.set(null);
    void fetch(kind, "");
  }

  // The menu closed (Escape, a press outside, the button): the next opening starts at the types.
  effect(() => {
    if (!filter().filterOpen()) untracked(() => {
      toTypes();
      // A retained CommandRef keeps the detached native Command and its typeahead bindings alive.
      // Release it before the queued focusTypes call can target the closed menu.
      typesRef = undefined;
    });
  });

  /** Escape: clear the search text, else go back to the types, else close. */
  let textCleared = false;
  function escape() {
    if (!once()) return;
    const kind = untracked(step);
    if (kind === null) {
      filter().controls.setFilterOpen(false);
      return;
    }
    if (untracked(query) !== "") {
      setQuery(kind, "");
      return;
    }
    // The search field already cleared its own text for this key: that was the step.
    if (textCleared) return;
    toTypes();
  }
  function setQuery(kind: FilterKind, text: string) {
    if (text === "" && untracked(query) !== "") {
      textCleared = true;
      queueMicrotask(() => {
        textCleared = false;
      });
    }
    query.set(text);
    void fetch(kind, text);
  }

  const chosen = (kind: FilterKind) => filter().filters()[FIELD[kind]];
  const typeItems = computed<ChoiceItem[]>(() => {
    const kinds = (props.issues.filterInfo()?.kinds ?? []).map((info) => ({
      id: info.kind,
      label: info.name,
      text: info.title,
      end: info.chosenText === "" ? null : info.chosenText,
      checked: false,
    }));
    const clear = props.shortcuts.labelOf("list.filter.clear");
    return [...kinds, { id: "clear", label: clear, text: clear, checked: false, disabled: !filter().active() }];
  });
  const valueItems = computed<ChoiceItem[]>(() => {
    const kind = step();
    if (kind === null) return [];
    const on = chosen(kind);
    return (list()?.choices ?? []).map((choice) => ({
      id: choice.id,
      label: choice.name,
      text: choice.text,
      detail: choice.detail ?? null,
      end: choice.missing ? null : choice.countText,
      checked: on.includes(choice.id),
    }));
  });

  return (
    <PopupMenu
      testID="filter-button"
      label={props.shortcuts.labelOf("list.filter")}
      keys={props.shortcuts.keyOf("list.filter")}
      icon="list-filter"
      width={300}
      selected={filter().active()}
      open={filter().filterOpen()}
      onOpenChange={(open) => filter().controls.setFilterOpen(open)}
      onCancel={escape}
      onOpen={focusTypes}
    >
      <If when={step() === null}>
        <ChoiceList
          testID="filter-types"
          label="Filter by"
          items={typeItems()}
          marks="none"
          autoFocus
          ref={(ref) => {
            typesRef = ref;
          }}
          onSelect={(id) => {
            if (id === "clear") {
              props.shortcuts.run("list.filter.clear");
              filter().controls.setFilterOpen(false);
            } else toValues(id as FilterKind);
          }}
          onCancel={escape}
        />
      </If>
      <If when={step()}>
        {(kind) => (
          <View testID="filter-values">
            <View class="flex-row items-center gap-2 border-b border-border px-2 py-1.5">
              <Button testID="filter-back" label="Back" variant="ghost" onPress={toTypes} />
              <Text role="header" class="flex-1 text-[13px] font-medium text-foreground">
                {list()?.title ?? ""}
              </Text>
            </View>
            <ChoiceList
              testID="filter-choices"
              label={list()?.title ?? "Values"}
              items={valueItems()}
              marks="box"
              searchable
              autoFocus
              query={query()}
              onQuery={(text) => setQuery(kind(), text)}
              placeholder={list()?.placeholder}
              empty={failure() ?? list()?.emptyText}
              footer={[list()?.note, list()?.cutText].filter((text) => text !== null && text !== undefined && text !== "").join(" ") || undefined}
              loading={loading()}
              onSelect={(id) => {
                filter().controls.toggle(kind(), id);
                void fetch(kind(), untracked(query));
              }}
              onCancel={escape}
            />
          </View>
        )}
      </If>
    </PopupMenu>
  );
}

import { cleanup, effect, Text, View } from "nsh";
import { Command, type CommandRef } from "nsh/base";

import { Icon } from "./icon";
import { forwardRef } from "./forward-ref";
import { Kbd } from "./kbd";
import { numberKey, takeNumbers } from "./menu-numbers";

/** One row of a [`ChoiceList`]. `label` is what screen readers say (it does not say that the row is
 * checked: NSH adds that from `checked`). `text`, `detail` and `end` are what the row draws. */
export interface ChoiceItem {
  id: string;
  label: string;
  text: string;
  detail?: string | null;
  end?: string | null;
  checked: boolean;
  disabled?: boolean;
}

/** A list of choices to pick from, on `nsh/base`'s `Command`: Up and Down move, Return and a press
 * choose, and a search field filters. It looks like nothing by itself: this file styles it.
 *
 * `marks` says how a checked row looks: `"box"` is a check box (several rows can be on), `"tick"` a
 * tick (one row is on), `"none"` nothing (a list of steps). A checked row has a mark and screen
 * readers say it is checked, so color is not the only sign. The caller answers the search itself
 * (`onQuery`): the rows are what it sends, never filtered here. */
export function ChoiceList(props: {
  testID: string;
  label: string;
  items: ChoiceItem[];
  marks: "box" | "tick" | "none";
  onSelect: (id: string) => void;
  /** Escape with no search text: close or go back. */
  onCancel: () => void;
  searchable?: boolean;
  query?: string;
  onQuery?: (text: string) => void;
  placeholder?: string;
  empty?: string;
  footer?: string | null;
  loading?: boolean;
  autoFocus?: boolean;
  /** Room for 13 rows before the list scrolls, for a menu whose choices must all be seen. Else 8. */
  tall?: boolean;
  /** The first ten rows show a number, and its key chooses the row (`menu-numbers.ts`). The layer of the menu must allow the keys. Not with a search field. */
  numbered?: boolean;
  /** How long the list is on screen before a row can be chosen in any way, in milliseconds (`UNREAD_MS` for a list that sends after another
   * list). NSH does not say if Return or a press chose. Default: 0. */
  chooseAfter?: number;
  /** What must be read before a choice, if it is not the rows. When it changes, `chooseAfter` starts again. */
  chooseAfterFor?: string | null;
  ref?: (ref: CommandRef) => void;
}) {
  // `renderItem` draws an item once and not its state, so it reads the item's text by ID when the
  // row is made. The state is drawn by `group-checked:` classes.
  const find = (id: string) => props.items.find((item) => item.id === id);
  // `Command`'s own `autoFocus` focuses only its search field. A list with no search field takes the focus here, once: without it, the arrow keys
  // and Return do nothing. It waits for a frame, because a dialog or popup that opens with the list takes the focus on its first frame in a real
  // window (headless tests do not show that: `native/menu-keyboard.test.tsx`). The ref is not kept (a kept `CommandRef` keeps a closed list and its
  // Esc).
  const give = forwardRef(props);
  let pending: number | undefined;
  cleanup(() => cancelAnimationFrame(pending)); // a list that goes at once is never asked for the focus
  const taken = (command: CommandRef) => {
    give(command);
    if (props.autoFocus === true && props.searchable !== true) pending = requestAnimationFrame(() => command.focus());
  };
  let waiting = props.chooseAfter !== undefined;
  effect(() => {
    void props.chooseAfterFor;
    const wait = props.chooseAfter;
    waiting = wait !== undefined;
    if (wait === undefined) return;
    const timer = setTimeout(() => (waiting = false), wait);
    return () => clearTimeout(timer);
  });
  const choose = (id: string) => {
    if (!waiting) props.onSelect(id);
  };
  if (props.numbered === true) cleanup(takeNumbers({ rows: () => props.items, choose }));
  const keyOf = (id: string) => (props.numbered === true ? numberKey(props.items.findIndex((item) => item.id === id)) : undefined);
  return (
    <Command
      testID={props.testID}
      ref={taken}
      accessibilityLabel={props.label}
      searchAccessibilityLabel={props.placeholder ?? props.label}
      items={props.items.map((item) => ({ id: item.id, label: item.label, disabled: item.disabled === true, checked: item.checked }))}
      searchable={props.searchable === true}
      filterable={false}
      query={props.searchable === true ? (props.query ?? "") : undefined}
      placeholder={props.placeholder}
      autoFocus={props.autoFocus}
      loading={props.loading}
      separator={false}
      searchBarClass="border-b border-border px-2"
      searchClass="h-8 text-[13px] text-foreground placeholder:text-muted-foreground"
      listClass={props.tall === true ? "max-h-108 p-1" : "max-h-64 p-1"}
      itemClass="group h-8 justify-center rounded-sm px-2 focus:bg-accent disabled:opacity-50"
      renderItem={(entry) => (
        <View class="w-full flex-row items-center gap-2">
          <If when={props.marks === "box"}>
            <View class="size-4 shrink-0 items-center justify-center rounded border border-input bg-background group-checked:border-primary group-checked:bg-primary">
              <View class="opacity-0 group-checked:opacity-100">
                <Icon name="check" tone="primary" small />
              </View>
            </View>
          </If>
          <If when={props.marks === "tick"}>
            <View class="size-4 items-center justify-center">
              <View class="opacity-0 group-checked:opacity-100">
                <Icon name="check" tone="foreground" small />
              </View>
            </View>
          </If>
          <Text class="min-w-0 shrink grow truncate text-[13px] text-foreground">{find(entry.id)?.text ?? entry.label}</Text>
          {/* Without enough room, the detail gets shorter first, then the name. The count never does. */}
          <If when={find(entry.id)?.detail}>{(detail) => <Text class="min-w-0 truncate text-xs text-muted-foreground" style={{ flexShrink: 100 }}>{detail()}</Text>}</If>
          <If when={find(entry.id)?.end}>{(end) => <Text class="shrink-0 text-xs tabular-nums text-muted-foreground">{end()}</Text>}</If>
          <If when={keyOf(entry.id)}>{(key) => <Kbd keys={key()} />}</If>
        </View>
      )}
      onSelect={(event) => choose(event.id)}
      onQueryChange={(event) => props.onQuery?.(event.query)}
      onCancel={props.onCancel}
      empty={<Text class="px-3 py-2 text-xs text-muted-foreground">{props.empty ?? ""}</Text>}
      footer={
        <If when={props.footer}>
          {(text) => (
            <View class="border-t border-border px-3 py-1.5">
              <Text testID={`${props.testID}:note`} class="text-xs leading-4 text-muted-foreground">{text()}</Text>
            </View>
          )}
        </If>
      }
    />
  );
}

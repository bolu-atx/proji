// A searchable list of the action list, in a dialog: the command palette and the shortcut help use
// this and differ only in their rows and the keys a row shows. `Command` (`nsh/base`) filters the
// rows itself, by the label, the group and the key text in the item's keywords, and its own Escape
// clears the search first and only then reports `onCancel`; the dialog keeps `closeOnEscape`, which
// closes it when the search field does not have the focus (docs/shortcuts.md, "Which action runs",
// rule 4).

import { Text, View } from "nsh";
import { Command, Dialog, type CommandItem } from "nsh/base";

import type { Action } from "../shortcuts/action";
import { CommandRow } from "./command-row";

export function CommandDialog(props: {
  /** The dialog's test ID. */
  testID: string;
  /** What screen readers call the dialog. */
  name: string;
  /** What screen readers call the list of rows. */
  listName: string;
  /** What screen readers call the search field. */
  searchLabel: string;
  placeholder: string;
  /** The short sentence that shows when nothing matches. */
  empty: string;
  emptyTestID: string;
  /** The dialog's classes: its width, its look. */
  class: string;
  open: () => boolean;
  /** The rows, made when the dialog opened. */
  rows: () => CommandItem[];
  /** The actions of the list, by ID, to find a row's keys. */
  actions: ReadonlyMap<string, Action>;
  /** The keys that a row shows. */
  keys: (action: Action) => readonly string[];
  /** A row was chosen (Return or a press). Left out, choosing a row does nothing. */
  onSelect?: (id: string) => void;
  onClose: () => void;
}) {
  return (
    <Dialog
      testID={props.testID}
      open={props.open()}
      animation="none"
      accessibilityLabel={props.name}
      onCancel={props.onClose}
      onOpenChange={(event) => {
        if (!event.open) props.onClose();
      }}
      class={`m-auto ${props.class}`}
      backdropClass="bg-background/60"
    >
      <Command
        testID={`${props.testID}-command`}
        items={props.rows()}
        autoFocus
        accessibilityLabel={props.listName}
        searchAccessibilityLabel={props.searchLabel}
        placeholder={props.placeholder}
        searchBarClass="h-10 flex-row items-center gap-2 border-b border-border px-3"
        searchClass="h-8 flex-1 bg-transparent text-[13px] text-popover-foreground placeholder:text-muted-foreground"
        listClass="max-h-[320px] p-1"
        itemClass="h-8 items-center rounded-md px-2 focus:bg-accent disabled:opacity-50"
        groupClass="px-2 pb-1 pt-2 text-[11px] font-medium text-muted-foreground"
        separator={false}
        empty={
          <View testID={props.emptyTestID} class="items-center px-2 py-6">
            <Text class="text-[13px] text-muted-foreground">{props.empty}</Text>
          </View>
        }
        renderItem={(entry) => {
          const action = props.actions.get(entry.id);
          return <CommandRow label={entry.label} keys={action === undefined ? [] : props.keys(action)} disabled={entry.disabled} />;
        }}
        onSelect={(event) => props.onSelect?.(event.id)}
      />
    </Dialog>
  );
}

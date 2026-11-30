// A searchable list of the action list, in a dialog: the command palette and the shortcut help use
// this and differ only in their rows and the keys a row shows. `Command` (`nsh/base`) filters the
// rows itself, by the label, the group and the key text in the item's keywords, and its own Escape
// clears the search first and only then reports `onCancel`; the dialog keeps `closeOnEscape`, which
// closes it when the search field does not have the focus (docs/shortcuts.md, "Which action runs",
// rule 4).

import { Text, View } from "nsh";
import type { JSX } from "nsh/types";
import { Command, Dialog, type CommandEntry, type CommandItem, type CommandRef } from "nsh/base";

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
  empty: string | (() => string);
  emptyTestID: string;
  /** The dialog's classes: its width, its look. */
  class: string;
  open: () => boolean;
  /** The rows, made when the dialog opened. */
  rows: () => CommandItem[];
  /** The actions of the list, by ID, to find a row's keys. Not used when `renderRow` draws the rows. */
  actions?: ReadonlyMap<string, Action>;
  /** The keys that a row shows. Not used when `renderRow` draws the rows. */
  keys?: (action: Action) => readonly string[];
  // The find window (story 6.1) answers its own search: these are what it adds. The palette and the help leave
  // them out, and then nothing changes for them.
  /** The query, owned by the caller (controlled). Left out: the field keeps its own. */
  query?: () => string;
  /** The person typed, or Escape cleared the field. */
  onQuery?: (query: string) => void;
  /** False when the caller's rows already are the answer to the query. Default true: `Command` filters. */
  filterable?: boolean;
  /** An answer is on its way. */
  loading?: () => boolean;
  /** What shows under the rows. */
  footer?: JSX.Element;
  /** Draws a row instead of an action's label and keys. */
  renderRow?: (entry: CommandEntry) => JSX.Element;
  /** The highlight moved: the item's ID, or `null`. */
  onHighlight?: (id: string | null) => void;
  /** The caller gets the `Command`, to move the highlight. */
  commandRef?: (command: CommandRef) => void;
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
        // Never `ref={props.commandRef}`: with no `commandRef`, NSH writes the node into `props`. That keeps the closed
        // `Command` and its Escape binding alive, so Esc no longer reaches the rest of the app.
        ref={(command: CommandRef) => props.commandRef?.(command)}
        items={props.rows()}
        query={props.query?.()}
        filterable={props.filterable}
        loading={props.loading?.()}
        footer={props.footer}
        onQueryChange={(event) => props.onQuery?.(event.query)}
        onHighlightChange={(event) => props.onHighlight?.(event.highlighted)}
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
            <Text class="text-[13px] text-muted-foreground">{typeof props.empty === "string" ? props.empty : props.empty()}</Text>
          </View>
        }
        renderItem={(entry) => {
          if (props.renderRow !== undefined) return props.renderRow(entry);
          const action = props.actions?.get(entry.id);
          return <CommandRow label={entry.label} keys={action === undefined || props.keys === undefined ? [] : props.keys(action)} disabled={entry.disabled} />;
        }}
        onSelect={(event) => props.onSelect?.(event.id)}
        onCancel={props.onClose}
      />
    </Dialog>
  );
}

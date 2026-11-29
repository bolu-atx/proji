// The find window (stories 6.1 and 6.2): one search field over the saved issues, with a "From Jira" section
// that fills only when the person asks. It uses the palette's dialog (`CommandDialog`), and so its layer, its
// focus return and its Escape order: `Command` clears the text first, and then the dialog closes. Rows are
// drawn here; every word on them comes from Rust.

import { cleanup, effect, Text, untracked, View } from "nsh";
import type { CommandEntry } from "nsh/base";

import { CommandDialog } from "../palette/command-dialog";
import type { Layers } from "../palette/layers";
import type { Shortcuts } from "../shortcuts/bind";
import { Button } from "../ui/button";
import { Kbd } from "../ui/kbd";
import { StatusIcon } from "../ui/status-icon";
import { MORE_ROW, SEARCH_ROW, type Find } from "./find-state";

/** One row: the status icon, the key, the title and the words after it. A row from Jira that is not saved
 * says so. */
function FindRow(props: { find: Find; shortcuts: Shortcuts; entry: CommandEntry }) {
  const entry = props.entry;
  if (entry.id === SEARCH_ROW || entry.id === MORE_ROW) {
    const key = entry.id === SEARCH_ROW ? props.shortcuts.keyOf("find.searchJira") : undefined;
    return (
      <View class="w-full flex-row items-center gap-2">
        <Text class="flex-1 truncate text-[13px] text-popover-foreground">{entry.label}</Text>
        <If when={key}>{(shown) => <Kbd keys={shown()} />}</If>
      </View>
    );
  }
  const row = props.find.rowOf(entry.id);
  if (row === null) return <Text class="text-[13px] text-popover-foreground">{entry.label}</Text>;
  const note = "sourceText" in row && !row.saved ? row.sourceText : null;
  return (
    <View class="w-full flex-row items-center gap-2">
      <StatusIcon kind={row.statusKind} />
      <Text class="shrink-0 text-[12px] tabular-nums text-muted-foreground">{row.key}</Text>
      <Text class="flex-1 truncate text-[13px] text-popover-foreground">{row.title}</Text>
      <Text class="shrink-0 text-[11px] text-muted-foreground">{note === null ? row.meta : `${row.meta} · ${note}`}</Text>
    </View>
  );
}

/** Under the rows: what is going on (Rust's sentences), the "try again" button of a failed read, and the buttons for
 * the keys of the window. */
function FindFooter(props: { find: Find; shortcuts: Shortcuts }) {
  const find = props.find;
  const key = (id: string) => props.shortcuts.keyOf(id);
  return (
    <View testID="find-footer" class="gap-2 border-t border-border px-3 py-2">
      <If when={find.error()}>
        {(text) => (
          <View testID="find-error" class="flex-row items-center gap-2">
            <Text class="flex-1 text-[12px] text-destructive">{text()}</Text>
            <Button testID="find-retry" label="Try again" onPress={find.retry} />
          </View>
        )}
      </If>
      <If when={find.loading() && find.read() === null && find.error() === null}>
        <Text testID="find-loading" class="text-[12px] text-muted-foreground">Loading saved issues…</Text>
      </If>
      <If when={find.read()}>
        {(read) => (
          <View class="gap-1">
            <If when={find.items().length > 0 && read().rows.length === 0 ? read().emptyText : null}>
              {(text) => <Text testID="find-empty-text" class="text-[12px] text-muted-foreground">{text()}</Text>}
            </If>
            <If when={read().cutText}>{(text) => <Text testID="find-cut" class="text-[12px] text-muted-foreground">{text()}</Text>}</If>
          </View>
        )}
      </If>
      <If when={find.jiraBusy()}>
        <Text testID="find-jira-busy" class="text-[12px] text-muted-foreground">Searching Jira…</Text>
      </If>
      <If when={find.jira()?.text ?? find.jiraNote()}>
        {(text) => <Text testID="find-jira-text" class="text-[12px] text-muted-foreground">{text()}</Text>}
      </If>
      <If when={find.jira()?.loadedText}>
        {(text) => <Text testID="find-jira-loaded" class="text-[12px] text-muted-foreground">{text()}</Text>}
      </If>
      <View class="flex-row items-center gap-2">
        <Button testID="find-search-jira" label="Search Jira" keys={key("find.searchJira")} disabled={!find.controls.canSearchJira()} onPress={() => props.shortcuts.run("find.searchJira")} />
        <Button testID="find-open-jira" label="Open in Jira" keys={key("find.openInJira")} disabled={!find.controls.hasResult()} onPress={() => props.shortcuts.run("find.openInJira")} />
        <Button testID="find-copy-key" label="Copy key" keys={key("find.copyKey")} disabled={!find.controls.hasResult()} onPress={() => props.shortcuts.run("find.copyKey")} />
      </View>
    </View>
  );
}

export function FindWindow(props: { find: Find; layers: Layers; shortcuts: Shortcuts }) {
  const find = props.find;
  let gone = false;
  cleanup(() => {
    gone = true;
  });
  // The layer decides if the window is open. The state starts and stops its work with it.
  effect(() => {
    const on = props.layers.id() === "find";
    untracked(() => (on ? find.opened() : find.closed()));
  });
  return (
    <CommandDialog
      testID="find"
      name="Find an issue"
      listName="Results"
      searchLabel="Find an issue"
      placeholder="Find an issue by key or title"
      empty={() => find.read()?.emptyText ?? "Nothing to show."}
      emptyTestID="find-empty"
      class="w-[680px] overflow-hidden rounded-(--radius) border border-border bg-popover shadow-2xl"
      open={() => props.layers.id() === "find"}
      rows={find.items}
      query={find.text}
      onQuery={find.setText}
      filterable={false}
      loading={find.loading}
      footer={<FindFooter find={find} shortcuts={props.shortcuts} />}
      renderRow={(entry) => <FindRow find={find} shortcuts={props.shortcuts} entry={entry} />}
      onHighlight={find.highlight}
      commandRef={find.setCommand}
      onSelect={(id) => {
        const later = find.choose(id);
        if (later === null) return;
        // The window closes first and the focus goes back. Then the result opens, so that opening it can move the focus.
        props.layers.close();
        requestAnimationFrame(() => {
          if (!gone) later();
        });
      }}
      onClose={() => {
        if (untracked(props.layers.id) === "find") props.layers.close();
      }}
    />
  );
}

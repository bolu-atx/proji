// The list of every open or unclear change (story 8.1 to 8.3): a change whose issue is not on screen can be found here. A change that was made
// but waits for a sync says so (Rust's state text). The issue's key is read by ID. Every word is Rust's.

import { Text, View } from "nsh";

import { Button } from "../ui/button";
import { ChangeRow } from "./change-rows";
import type { Changes } from "./changes-state";
import { ChangeDialog } from "./dialog";

export function ChangesList(props: { changes: Changes }) {
  const list = () => props.changes.list();
  return (
    <ChangeDialog testID="changes-list" name="Open changes" title="Open changes" open={props.changes.menu() === "list"} onCancel={props.changes.controls.escape} width={520}>
      <View class="max-h-96 gap-2 p-3">
        <If when={list() === null && props.changes.listError() === null}>
          <Text testID="changes-list-loading" role="group" class="text-[13px] text-muted-foreground">Loading the changes…</Text>
        </If>
        <If when={props.changes.listError()}>{(text) => <Text testID="changes-list-error" class="text-xs leading-4 text-muted-foreground">{text()}</Text>}</If>
        <If when={list()?.problem}>{(text) => <Text testID="changes-list-problem" class="text-xs leading-4 text-muted-foreground">{text()}</Text>}</If>
        <If when={list() !== null && list()?.changes.length === 0 && !list()?.problem}>
          <Text testID="changes-list-empty" class="text-[13px] text-muted-foreground">No change is open.</Text>
        </If>
        <Each of={list()?.changes ?? []} key={(change) => change.localId}>
          {(change) => (
            <View class="gap-1">
              <ChangeRow change={change()} changes={props.changes} heading={props.changes.listKeys()[change().issueId] ?? null} />
              <View class="flex-row pl-2">
                <Button testID={`change:${change().localId}:show`} label="Show the issue" onPress={() => props.changes.controls.showIssue(change().issueId)} />
              </View>
            </View>
          )}
        </Each>
      </View>
      <View class="flex-row items-center justify-end border-t border-border px-3 py-2">
        <Button testID="changes-list-close" label="Close" onPress={props.changes.controls.close} />
      </View>
    </ChangeDialog>
  );
}

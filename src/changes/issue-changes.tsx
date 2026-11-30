// The changes of the shown issue, in the details pane (story 8.1 to 8.3, rule "results and pending changes"): pending, unclear, and why a change did not
// work, in Rust's words with an icon, and the buttons. The section is there only when the issue has a change or a message.

import { Text, View } from "nsh";

import type { Changes } from "./changes-state";
import { ChangeRow } from "./change-rows";

/** True if the section has something to show for this issue. */
export function hasChanges(changes: Changes, issueId: string | null): boolean {
  const read = changes.pane();
  return issueId !== null && read !== null && read.issueId === issueId && (read.changes.length > 0 || (read.problem !== null && read.problem !== undefined));
}

export function IssueChanges(props: { changes: Changes; issueId: string }) {
  const read = () => {
    const now = props.changes.pane();
    return now !== null && now.issueId === props.issueId ? now : null;
  };
  return (
    <View testID="issue-changes" role="group" accessibilityLabel="Changes to Jira for this issue" class="gap-2 px-4">
      <Text role="header" class="text-xs font-medium text-muted-foreground">Changes to Jira</Text>
      <If when={read()?.problem}>{(text) => <Text testID="issue-changes-problem" class="text-xs leading-4 text-muted-foreground">{text()}</Text>}</If>
      <Each of={read()?.changes ?? []} key={(change) => change.localId}>
        {(change) => <ChangeRow change={change()} changes={props.changes} />}
      </Each>
    </View>
  );
}

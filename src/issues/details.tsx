import { Text, View } from "nsh";

import type { Shortcuts } from "../shortcuts/bind";
import { Button } from "../ui/button";
import { StatusIcon } from "../ui/status-icon";
import type { Issues } from "./issues-state";

function Fact(props: { label: string; value: string }) {
  return (
    <If when={props.value !== ""}>
      <View class="min-h-7 flex-row items-start gap-3 py-1">
        <Text class="w-16 shrink-0 text-xs text-muted-foreground">{props.label}</Text>
        <Text class="flex-1 text-[13px] leading-5 text-foreground">{props.value}</Text>
      </View>
    </If>
  );
}

/** The details pane: a small summary of the selected issue, from the row that Rust made. Full
 * details come in M4. With no selection it shows one sentence. */
export function IssueDetails(props: { issues: Issues; shortcuts: Shortcuts }) {
  return (
    <View testID="details" class="flex-1 p-4">
      <If
        when={props.issues.selectedRow()}
        else={
          <View testID="details:empty" class="flex-1 items-center justify-center">
            <Text class="text-[13px] leading-5 text-muted-foreground">Select an issue to see it here.</Text>
          </View>
        }
      >
        {(row) => (
          <View testID="details:summary" class="gap-3">
            <View class="gap-1">
              <Text class="text-xs tabular-nums text-muted-foreground">{row().key}</Text>
              <Text testID="details:title" class="text-lg font-semibold leading-6 text-foreground">{row().title}</Text>
            </View>
            <View class="flex-row items-center gap-2">
              <StatusIcon kind={row().statusKind} />
              <Text class="text-[13px] text-foreground">{row().statusName}</Text>
            </View>
            <View class="gap-0.5">
              <Fact label="Parent" value={row().parentKey} />
              <Fact label="Created" value={row().dateText} />
              <Fact label="Updated" value={row().updatedText} />
              <Fact label="Due" value={row().dueText} />
              <Fact label="Labels" value={row().labelsText} />
            </View>
            <If when={row().kind === "issue"}>
              <View class="flex-row flex-wrap gap-2">
                <Button testID="details:open" label={props.shortcuts.labelOf("issue.openInJira")} onPress={() => props.shortcuts.run("issue.openInJira")} />
                <Button testID="details:copy" label={props.shortcuts.labelOf("issue.copyKey")} onPress={() => props.shortcuts.run("issue.copyKey")} />
              </View>
            </If>
          </View>
        )}
      </If>
    </View>
  );
}

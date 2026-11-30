import { Text, View } from "nsh";

import { DisplayMenu } from "../fields/display-menu";
import { FilterMenu } from "../issues/filter-menu";
import type { Issues } from "../issues/issues-state";
import { NoticeRow } from "../issues/view-header";
import { Button } from "../ui/button";
import { IconButton } from "../ui/icon-button";
import { Icon } from "../ui/icon";
import type { Shortcuts } from "../shortcuts/bind";
import { BoardBanner, BoardBar, BoardChips } from "./board-bar";
import { BoardStates } from "./board-states";
import { MoveMenu } from "./move-menu";
import { isUnclear } from "./move-result";
import { PlanList } from "./plan-list";
import type { Planning } from "./planning-state";

/** The main area of Planning: the bar, the banner and the chips above the groups, then what the state calls for. */
export function PlanningMain(props: { planning: Planning; issues: Issues; shortcuts: Shortcuts }) {
  const { planning, shortcuts } = props;
  const read = () => planning.read();
  return (
    <View class="flex-1">
      <BoardBar
        choice={planning.choice}
        shortcuts={shortcuts}
        screen={() => read()?.screen ?? null}
        count={() => read()?.countText ?? ""}
        extra={
          <View role="group" accessibilityLabel="Groups and filter" class="flex-row items-center gap-1">
            <IconButton testID="close-all" icon="chevrons-down-up" label={shortcuts.labelOf("list.closeAll")} keys={shortcuts.keyOf("list.closeAll")} disabled={planning.mode() !== "ready"} onPress={() => shortcuts.run("list.closeAll")} />
            <IconButton testID="open-all" icon="chevrons-up-down" label={shortcuts.labelOf("list.openAll")} keys={shortcuts.keyOf("list.openAll")} disabled={planning.mode() !== "ready"} onPress={() => shortcuts.run("list.openAll")} />
            <MoveMenu planning={planning} shortcuts={shortcuts} />
            <DisplayMenu display={planning.display} shortcuts={shortcuts} note="Kept for this board. A narrow window hides columns, so that titles stay readable." />
            <FilterMenu issues={planning} shortcuts={shortcuts} />
          </View>
        }
      />
      <NoticeRow notice={() => planning.choice.notice() ?? props.issues.notice()} />
      <BoardBanner screen={() => read()?.screen ?? null} />
      <ReadProblem planning={planning} shortcuts={shortcuts} />
      <MoveError planning={planning} />
      <MoveResult planning={planning} shortcuts={shortcuts} />
      <BoardChips host={planning} shortcuts={shortcuts} />
      <If when={planning.mode() === "ready"}>
        <PlanList planning={planning} />
      </If>
      <BoardStates
        mode={planning.mode}
        choice={planning.choice}
        shortcuts={shortcuts}
        text={() => read()?.screen.text ?? ""}
        syncing={() => read()?.screen.syncingText ?? ""}
        failed={() => planning.readError()}
      />
    </View>
  );
}

/** The move answers that were not all done (story 8.4, point B2), the newest first: Rust's summary
 * and each issue's key, title and what to do, in Rust's words. A newer answer never hides an unclear
 * one. Each has its own "Check again", "Close without checking" (with Rust's warning and a yes, never
 * skipped) and "Dismiss", which act on its change by its local ID. The palette's actions
 * (`plan.resultCheck`, `plan.resultClose`, `plan.resultDismiss`) run the same code on the first result
 * that can be. Text, never color only. A result belongs to the board it was sent from: another board
 * never shows it. */
function MoveResult(props: { planning: Planning; shortcuts: Shortcuts }) {
  const { planning, shortcuts } = props;
  const keyOf = (issueId: string) => props.planning.rowOf(issueId)?.key ?? issueId;
  return (
    <If when={planning.results().length > 0}>
      <View testID="move-result" role="alert" class="shrink-0 border-b border-border bg-muted">
        <Each of={planning.results()} key={(result) => result.localId ?? "none"}>
          {(result) => {
            const id = () => result().localId ?? "none";
            return (
              <View testID={`move-result:${id()}`} class="gap-1 px-4 py-2">
                <Text testID="move-result-summary" class="text-xs font-medium text-foreground">{result().summary}</Text>
                {result().issues.map((issue) => (
                  <Text testID={`move-result-${issue.issueId}`} class="text-xs leading-4 text-muted-foreground">{`${keyOf(issue.issueId)}: ${issue.title}. ${issue.whatToDo}`}</Text>
                ))}
                <View class="flex-row items-center justify-end gap-2">
                  <If when={result().localId != null && isUnclear(result())}>
                    <Button testID={`move-result-check:${id()}`} label={shortcuts.labelOf("plan.resultCheck")} disabled={!planning.resultReady(result())} onPress={() => planning.controls.resultCheck(result())} />
                    <Button testID={`move-result-close:${id()}`} label={shortcuts.labelOf("plan.resultClose")} disabled={!planning.resultReady(result())} onPress={() => planning.controls.resultClose(result())} />
                  </If>
                  <Button testID={`move-result-dismiss:${id()}`} label={shortcuts.labelOf("plan.resultDismiss")} onPress={() => planning.controls.resultDismiss(result())} />
                </View>
              </View>
            );
          }}
        </Each>
      </View>
    </If>
  );
}

/** A failed read above saved data (story 8.4, point 4): the old rows stay, a move that waits for a
 * newer read stays locked, and the person sees why and which action reads again. Only a good,
 * newer read unlocks moves. */
function ReadProblem(props: { planning: Planning; shortcuts: Shortcuts }) {
  const text = () => (props.planning.read() === null ? null : props.planning.readError());
  return (
    <If when={text()}>
      {(words) => (
        <View testID="read-problem" role="alert" class="shrink-0 flex-row items-center gap-3 border-b border-border bg-muted px-4 py-2">
          <Icon name="triangle-alert" tone="warning" />
          <Text class="flex-1 text-xs leading-4 text-muted-foreground">{words()}</Text>
          <Button testID="read-problem-action" label={props.shortcuts.labelOf("board.refresh")} onPress={() => props.shortcuts.run("board.refresh")} />
        </View>
      )}
    </If>
  );
}

/** A thrown error from `moveIssues` after a send (story 8.4, point A6): the result is not known, and
 * proji will not send it again. It stays until the person dismisses it: no read clears it. Text,
 * never color only, like the other banners. */
function MoveError(props: { planning: Planning }) {
  const text = () => props.planning.moveError();
  return (
    <If when={text()}>
      {(words) => (
        <View testID="move-error" role="alert" class="shrink-0 flex-row items-center gap-3 border-b border-border bg-muted px-4 py-2">
          <Icon name="triangle-alert" tone="warning" />
          <Text class="flex-1 text-xs leading-4 text-muted-foreground">{words()}</Text>
          <IconButton testID="move-error-dismiss" icon="x" label="Dismiss this message" onPress={() => props.planning.dismissMoveError()} />
        </View>
      )}
    </If>
  );
}

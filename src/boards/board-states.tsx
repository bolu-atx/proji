import { Text, View } from "nsh";

import { Loading, Message } from "../issues/states";
import type { Shortcuts } from "../shortcuts/bind";
import { Button } from "../ui/button";
import type { BoardMode } from "./board-mode";
import type { BoardChoice } from "./board-state";

/** Everything the main area of Planning and Sprint shows when it shows no board: loading, a failed read, no project, no board, a choice,
 * a first read that runs, or the state of the board (not supported, no permission, not available, never read, failed, no sprints).
 * Every sentence is Rust's (`screen.text`, `noProjectText`, `noBoardsText`, `syncingText`) or the message of a failed call. */
export function BoardStates(props: { mode: () => BoardMode; choice: BoardChoice; shortcuts: Shortcuts; text: () => string; syncing: () => string; failed: () => string | null }) {
  const { choice, shortcuts } = props;
  const picker = () => choice.picker();
  return (
    <>
      <If when={props.mode() === "loading"}>
        <Loading />
      </If>
      <If when={props.mode() === "failed"}>
        <Message
          testID="state:failed"
          icon="triangle-alert"
          text={props.failed() ?? choice.pickerError() ?? ""}
          button={<Button testID="state:action" label={shortcuts.labelOf("list.reload")} onPress={() => shortcuts.run("list.reload")} />}
        />
      </If>
      <If when={props.mode() === "noProject"}>
        <Message
          testID="state:noProject"
          icon="list-checks"
          text={picker()?.noProjectText ?? ""}
          button={<Button testID="state:action" label={shortcuts.labelOf("sync.now")} icon="refresh-cw" onPress={() => shortcuts.run("sync.now")} />}
        />
      </If>
      <If when={props.mode() === "chooseProject"}>
        <View testID="state:chooseProject" class="flex-1 items-center justify-center gap-3 p-4">
          <Text class="text-center text-[13px] leading-5 text-foreground">Choose a project to see its boards.</Text>
          <View class="max-w-md flex-row flex-wrap items-center justify-center gap-2">
            <Each of={picker()?.projects ?? []} key={(project) => project.key}>
              {(project) => <Button testID={`choose:${project().key}`} label={`${project().name} (${project().key})`} onPress={() => choice.controls.chooseProject(project().key)} />}
            </Each>
          </View>
        </View>
      </If>
      <If when={props.mode() === "noBoards"}>
        <Message
          testID="state:noBoards"
          icon="list-checks"
          text={picker()?.noBoardsText ?? ""}
          detail={picker()?.listText}
          button={<Button testID="state:action" label={shortcuts.labelOf("sync.now")} icon="refresh-cw" onPress={() => shortcuts.run("sync.now")} />}
        />
      </If>
      <If when={props.mode() === "chooseBoard"}>
        <View testID="state:chooseBoard" class="flex-1 items-center justify-center gap-3 p-4">
          <Text class="text-center text-[13px] leading-5 text-foreground">Choose a board. proji then syncs it.</Text>
          <If when={picker()?.listText}>{(text) => <Text class="max-w-md text-center text-xs leading-5 text-muted-foreground">{text()}</Text>}</If>
          <View class="max-w-md gap-2">
            <Each of={picker()?.boards ?? []} key={(board) => String(board.id)}>
              {(board) => (
                <View class="items-center gap-1">
                  <Button testID={`choose-board:${board().id}`} label={board().name} onPress={() => void choice.controls.chooseBoard(board().id)} />
                  <If when={board().text}>{(text) => <Text class="text-center text-xs leading-4 text-muted-foreground">{text()}</Text>}</If>
                </View>
              )}
            </Each>
          </View>
        </View>
      </If>
      <If when={props.mode() === "syncing"}>
        <Message testID="state:syncing" icon="loader-circle" text={props.syncing()} detail={props.text()} />
      </If>
      <If when={props.mode() === "state"}>
        <Message
          testID="state:board"
          icon="triangle-alert"
          text={props.text()}
          button={<Button testID="state:action" label={shortcuts.labelOf("board.refresh")} icon="refresh-cw" onPress={() => shortcuts.run("board.refresh")} />}
        />
      </If>
    </>
  );
}

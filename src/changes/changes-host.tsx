// All the change screens in one place for the window: the status menu, the assignee menu, the label menu, the parent menu, the comment editor, the list of open changes, and the
// question before an unclear change is closed. Each is a layer (`changes-state.ts`). The layout draws this over everything, like the find window.

import { Text, View } from "nsh";

import type { Shortcuts } from "../shortcuts/bind";
import { Button } from "../ui/button";
import { AssigneeMenu } from "./assignee-menu";
import { ChangesList } from "./changes-list";
import type { Changes } from "./changes-state";
import { CommentEditor } from "./comment-editor";
import { LabelsMenu } from "./labels-menu";
import { ParentMenu } from "./parent-menu";
import { ChangeDialog } from "./dialog";
import { QuitWarning } from "./quit-question";
import type { Quit } from "./quit-state";
import { StatusMenu } from "./status-menu";

/** The warning before an unclear change is closed without a check. The words are Rust's. Cancel has the focus. */
function CloseWarning(props: { changes: Changes }) {
  const question = () => props.changes.closing();
  return (
    <ChangeDialog testID="close-question" name="Close without checking?" title="Close without checking?" open={question() !== null} onCancel={props.changes.controls.cancelClose} question width={420}>
      <View class="gap-1 px-3 py-3">
        <Text testID="close-question-title" class="text-[13px] font-medium leading-5 text-popover-foreground">{question()?.title ?? ""}</Text>
        <Text testID="close-question-text" class="text-xs leading-4 text-muted-foreground">{question()?.whatToDo ?? ""}</Text>
      </View>
      <View class="flex-row items-center justify-end gap-2 px-3 pb-3">
        <Button testID="close-question-cancel" label="Cancel" variant="primary" onPress={props.changes.controls.cancelClose} ref={(node) => setTimeout(() => node.focus(), 0)} />
        <Button testID="close-question-yes" label="Close without checking" variant="destructive" onPress={props.changes.controls.confirmClose} />
      </View>
    </ChangeDialog>
  );
}

/** The screens, for `AppLayout`'s `overlay` prop. */
export function ChangesHost(props: { changes: Changes; quit: Quit; shortcuts: Shortcuts }) {
  return (
    <>
      <StatusMenu changes={props.changes} shortcuts={props.shortcuts} />
      <AssigneeMenu changes={props.changes} />
      <LabelsMenu changes={props.changes} />
      <ParentMenu changes={props.changes} />
      <CommentEditor changes={props.changes} shortcuts={props.shortcuts} />
      <ChangesList changes={props.changes} />
      <CloseWarning changes={props.changes} />
      {/* The last one, so it is above every other screen. */}
      <QuitWarning quit={props.quit} />
    </>
  );
}

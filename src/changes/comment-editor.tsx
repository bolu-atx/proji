// The comment editor (story 8.3): a plain text field of several lines in a dialog, so it works in all four views. It shows loading, a failed
// read (with a button to read again), Rust's words for a save that did not work or a post that was refused, and says BEFORE the person types that
// posting is not available, when it is not. The text is only drawn here: it is never logged, stored, or put in a name or a tooltip.
// Both questions have Cancel in focus.

import { Text, View } from "nsh";
import { Input } from "nsh/base";

import type { Shortcuts } from "../shortcuts/bind";
import { Button } from "../ui/button";
import { Icon } from "../ui/icon";
import { AnswerLine, NoteLine } from "./answer-line";
import type { Changes } from "./changes-state";
import { ChangeDialog } from "./dialog";

/** The question that needs a yes before a post. Cancel has the focus, so that Return cannot say yes by accident. */
function PostQuestion(props: { changes: Changes }) {
  const composer = props.changes.comment;
  return (
    <ChangeDialog testID="comment-question" name="Post the comment?" title="Post the comment?" open={composer.question() !== null} onCancel={composer.cancelQuestion} question width={420}>
      <View class="gap-1 px-3 py-3">
        <Text testID="comment-question-title" class="text-[13px] font-medium leading-5 text-popover-foreground">{composer.question()?.title ?? ""}</Text>
        <Text testID="comment-question-text" class="text-xs leading-4 text-muted-foreground">{composer.question()?.whatToDo ?? ""}</Text>
      </View>
      <View class="flex-row items-center justify-end gap-2 px-3 pb-3">
        <Button testID="comment-question-cancel" label="Cancel" variant="primary" onPress={composer.cancelQuestion} ref={(node) => setTimeout(() => node.focus(), 0)} />
        <Button testID="comment-question-yes" label={composer.question()?.kind === "repost" ? "Post again anyway" : "Post anyway"} variant="destructive" onPress={composer.confirm} />
      </View>
    </ChangeDialog>
  );
}

export function CommentEditor(props: { changes: Changes; shortcuts: Shortcuts }) {
  const composer = props.changes.comment;
  const title = () => {
    const subject = composer.subject();
    return subject === null ? "Write a comment" : `Comment on ${subject.key}`;
  };
  return (
    <>
      <ChangeDialog testID="comment-editor" name={title()} title={title()} open={props.changes.menu() === "comment"} onCancel={() => void composer.requestClose()} width={560}>
        <If when={composer.notAvailable()}>{(text) => <NoteLine testID="comment-unavailable" text={text()} />}</If>
        <If when={composer.phase() === "loading"}>
          <View testID="comment-loading" role="group" accessibilityLabel="Loading the draft" class="px-3 py-3">
            <Text class="text-[13px] text-muted-foreground">Loading the draft…</Text>
          </View>
        </If>
        <If when={composer.phase() === "failed"}>
          <NoteLine testID="comment-read-problem" text={composer.readProblem() ?? ""} />
          <View class="flex-row items-center justify-end px-3 pb-3">
            <Button testID="comment-read-again" label="Read the draft again" onPress={composer.retryRead} />
          </View>
        </If>
        <If when={composer.phase() === "ready"}>
          <View class="px-3 py-2">
            <Input
              testID="comment-text"
              multiline
              autoFocus
              submitBehavior="newline"
              autoCapitalize="sentences"
              accessibilityLabel="Comment"
              placeholder="Write a comment"
              value={composer.text()}
              onChange={(event) => composer.setText(event.value)}
              class="h-36 rounded-md border border-input bg-background px-2.5 py-2 text-[13px] leading-5 text-foreground placeholder:text-muted-foreground focus-visible:outline-2 focus-visible:outline-ring"
            />
          </View>
          <View testID="comment-state" role="group" accessibilityLiveRegion="polite" class="flex-row items-center gap-2 px-3 pb-1">
            <Icon name={composer.saveProblem() !== null ? "triangle-alert" : composer.saving() || composer.unsaved() ? "loader-circle" : "circle-check"} tone="muted" small />
            <Text class="flex-1 text-xs leading-4 text-muted-foreground">
              {composer.saveProblem() ?? (composer.saving() ? "Saving the draft…" : composer.unsaved() ? "Not saved yet" : "Draft saved")}
            </Text>
          </View>
          <If when={composer.closeBlocked()}>
            <Text testID="comment-close-blocked" class="px-3 pb-1 text-xs leading-4 text-muted-foreground">The last change is not saved. Press Esc again to close without saving it.</Text>
          </If>
          <If when={composer.result()}>{(answer) => <AnswerLine testID="comment-result" answer={answer()} />}</If>
          <View class="flex-row items-center justify-end gap-2 px-3 pb-3">
            <If when={composer.saveProblem() !== null}>
              <Button testID="comment-save-again" label="Save the draft again" disabled={composer.saving()} onPress={composer.saveAgain} />
            </If>
            <Button testID="comment-close" label="Close" onPress={() => void composer.requestClose()} />
            <Button
              testID="comment-post"
              label={props.shortcuts.labelOf("changes.post")}
              keys={props.shortcuts.keyOf("changes.post")}
              variant="primary"
              disabled={!composer.canPost()}
              onPress={() => props.shortcuts.run("changes.post")}
            />
          </View>
        </If>
      </ChangeDialog>
      <PostQuestion changes={props.changes} />
    </>
  );
}

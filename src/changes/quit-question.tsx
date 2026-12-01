// Draws the question of `quit-state.ts`. The button that stays has the focus, so a stray Return never loses a change.

import { Text, View } from "nsh";

import { Button } from "../ui/button";
import { ChangeDialog } from "./dialog";
import type { Quit } from "./quit-state";

export function QuitWarning(props: { quit: Quit }) {
  const question = () => props.quit.question();
  const closes = () => question()?.leaving === "close";
  return (
    <ChangeDialog testID="quit-question" name={question()?.title ?? ""} title={question()?.title ?? ""} open={question() !== null} onCancel={props.quit.keepOpen} question width={420}>
      <View class="px-3 py-3">
        <Text testID="quit-question-text" class="text-xs leading-4 text-muted-foreground">{question()?.text ?? ""}</Text>
      </View>
      <View class="flex-row items-center justify-end gap-2 px-3 pb-3">
        <Button testID="quit-question-keep" label={closes() ? "Keep the window open" : "Keep proji open"} variant="primary" onPress={props.quit.keepOpen} ref={(node) => setTimeout(() => node.focus(), 0)} />
        <Button testID="quit-question-quit" label={closes() ? "Close the window" : "Quit"} variant="destructive" onPress={props.quit.leaveNow} />
      </View>
    </ChangeDialog>
  );
}

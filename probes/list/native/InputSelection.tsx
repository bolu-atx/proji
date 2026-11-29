// Smallest example: no database, worker, List, or background updates.
import { mount, signal, Text, View, type InputRef } from "nsh";
import { Button, Input } from "nsh/base";
import { Window } from "nsh/desktop";

function InputSelection() {
  let input: InputRef | undefined;
  const text = signal("abcdefghi");
  return <View class="flex-1 bg-background">
    <Input ref={input} testID="draft" accessibilityLabel="Draft" value={text()} onChange={({value}) => text.set(value)}
      class="h-7 border border-input text-foreground" />
    <Button testID="replace" onPress={() => {
      input!.focus();
      input!.setSelection(2,5);
      input!.insertText("X");
    }}><Text>Replace selected text</Text></Button>
    <Text testID="value" class="text-foreground">{`value: ${text()}`}</Text>
  </View>;
}
mount(() => <Window id="main">{InputSelection}</Window>);

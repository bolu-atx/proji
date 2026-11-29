// Native input surface: uses the same Rust worker, reader and List as the probe.
import { cleanup, mount, signal, Text, View, type InputRef } from "nsh";
import { Button, Input } from "nsh/base";
import { Window } from "nsh/desktop";
import { Session, shownRevision } from "../src/background";
import { layout, load } from "../src/state";
import { RowList } from "../src/views/RowList";

function BackgroundInput() {
  load();
  const session = new Session();
  const text = signal("abcdefghi");
  const result = signal("loading");
  const focused = signal(false);
  let input: InputRef | undefined;
  void session.start(0).then(() => result.set("ready"), (e) => result.set(String(e)));
  cleanup(() => { void session.stop().catch(console.error); });
  const check = async (range: boolean) => {
    input!.focus();
    input!.setSelection(2, range ? 5 : 2);
    // No focus or selection commands occur between these commits and insertion.
    for (let n = 0; n < 4; n++) {
      await session.feed!.step();
      await session.request();
      if (!focused()) throw new Error("input lost focus");
    }
    input!.insertText("X");
    result.set(`inserted r${shownRevision()}`);
  };
  return <View class="flex-1 bg-background">
    <Button testID="status" onPress={() => layout.set("status")}><Text>Status</Text></Button>
    <Button testID="cursor" onPress={() => { void check(false).catch((e) => result.set(`ERROR ${e}`)); }}><Text>Check caret</Text></Button>
    <Button testID="range" onPress={() => { void check(true).catch((e) => result.set(`ERROR ${e}`)); }}><Text>Check selected range</Text></Button>
    <Input ref={input} testID="draft" accessibilityLabel="Draft" class="h-7 border border-input text-foreground"
      value={text()} onChange={({value}) => text.set(value)} onFocus={() => focused.set(true)} onBlur={() => focused.set(false)} />
    <Text>{`${result()} value: ${text()}`}</Text>
    <View class="flex-1"><RowList layout={layout()} /></View>
  </View>;
}
mount(() => <Window id="main">{BackgroundInput}</Window>);

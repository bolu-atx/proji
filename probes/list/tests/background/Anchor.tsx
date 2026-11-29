// Minimal scroll contract check before introducing a background feed.
import { List, mount, signal, Text, View, type ListRef } from "nsh";
import { Button } from "nsh/base";
import { Window } from "nsh/desktop";

function Anchor() {
  let list: ListRef | undefined;
  const rows = signal(Array.from({ length: 100 }, (_, n) => `issue-${n}`));
  const result = signal("ready");
  const change = async () => {
    const at = await list!.measureScrollPosition();
    if (!at) throw new Error("no anchor");
    const id = rows()[at.index];
    const next = rows().filter((r) => r !== id);
    next.splice(70, 0, id);
    rows.set(next);
    list!.scrollToIndex({ index: 70, viewOffset: -at.offset, animated: false });
    const after = await list!.measureScrollPosition();
    result.set(JSON.stringify({ id, before: at, after, found: after && rows()[after.index] }));
  };
  return <View class="flex-1 bg-background">
    <Button onPress={() => { void change(); }}><Text>Move anchor</Text></Button>
    <Text testID="result">{result()}</Text>
    <List ref={list} testID="list" class="flex-1" each={rows()} keyExtractor={(r) => r} estimatedItemSize={36}>
      {(row) => <View testID={row()} class="h-9"><Text class="text-foreground">{row()}</Text></View>}
    </List>
  </View>;
}
mount(() => <Window id="main">{Anchor}</Window>);

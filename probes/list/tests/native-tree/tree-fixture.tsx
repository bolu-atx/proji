// A bare NSH `Tree` of seven rows, with the app's keys `j`, `k`, `t` and a `g i` sequence, to show
// what the Tree does with those keys while it has the keyboard focus. `guarded` makes the app's
// keys `overFocused`, which is the probe's fix. It is not the probe's own tree.

import { keymap, signal, Text, View } from "nsh";
import { Tree, type TreeRef } from "nsh/base";

const ITEMS = ["Alpha", "Jolt", "Kite", "Tango", "Golf", "India", "Zulu"].map((label, i) => ({ id: String(i + 1), label }));

export function KeyedTree(props: { guarded: boolean }) {
  const selected = signal<string | null>("1");
  const log = signal("");
  let tree: TreeRef | undefined;
  const options = { overFocused: props.guarded };
  const ours = (name: string) => () => log.update((l) => l + name);
  keymap.bind("j", ours("j"), options);
  keymap.bind("k", ours("k"), options);
  keymap.bind("t", ours("t"), options);
  keymap.bind("down", ours("D"), options);
  keymap.bind("up", ours("U"), options);
  keymap.bind(
    "g",
    () => {
      log.update((l) => l + "g");
      const stop = keymap.bind("i", () => { log.update((l) => l + "i"); stop(); }, options);
    },
    options,
  );
  return (
    <View testID="root" class="flex-1 bg-background">
      <Text testID="log">{`log:${log()}`}</Text>
      <Text testID="selected">{`selected:${selected()}`}</Text>
      <Text testID="focus" onPress={() => tree?.focus()}>focus</Text>
      <Tree ref={tree} testID="tree" class="flex-1" items={ITEMS} selected={selected()} onSelectedChange={({ selected: s }) => selected.set(s)} />
    </View>
  );
}

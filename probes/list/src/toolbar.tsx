// The probe's header: the layout, the tree component, the order, and what is selected. Each button
// calls the action that its key calls, and shows that key.

import { Text, View } from "nsh";

import { reorder, setTreeImpl, switchLayout } from "./actions";
import { hint } from "./keybindings";
import { indexById, items, issues, lastGo, layout, order, runStatus, selectedId, tree, treeImpl } from "./state";

function Button(props: { label: string; hint?: string; active?: boolean; testID: string; onPress: () => void }) {
  return (
    <View
      class="h-7 flex-row items-center gap-2 rounded-md border border-input px-3"
      classList={{ "bg-accent": props.active === true, "hover:bg-accent/50": props.active !== true }}
      role="button"
      testID={props.testID}
      accessibilityLabel={props.label}
      accessibilityState={{ selected: props.active === true }}
      onPress={props.onPress}
    >
      <Text class="text-xs font-medium text-foreground">{props.label}</Text>
      <If when={props.hint}>
        <Text class="text-xs text-muted-foreground">{props.hint ?? ""}</Text>
      </If>
    </View>
  );
}

export function Toolbar() {
  const selectedKey = () => {
    const id = selectedId();
    if (id === null) return "none";
    return tree().byId.get(id)?.issue.key ?? id;
  };
  return (
    <View class="h-11 flex-row items-center gap-2 border-b border-border px-4">
      <Button label="Tree" active={layout() === "tree"} testID="layout-tree" onPress={() => layout() !== "tree" && switchLayout()} />
      <Button label="Status" active={layout() === "status"} testID="layout-status" onPress={() => layout() !== "status" && switchLayout()} />
      <Text class="text-xs text-muted-foreground">Switch layout</Text>
      <Text class="text-xs text-foreground" testID="hint-layout">{hint("layout.toggle")}</Text>
      <View class="w-4" />
      <Button label="Tree component" active={treeImpl() === "nsh-tree"} testID="impl-tree" onPress={() => setTreeImpl("nsh-tree")} />
      <Button label="Flat list" active={treeImpl() === "flat-list"} testID="impl-list" onPress={() => setTreeImpl("flat-list")} />
      <View class="w-4" />
      <Button label={`Order: ${order()}`} hint={hint("order.cycle")} testID="reorder" onPress={reorder} />
      <View class="flex-1" />
      <If when={runStatus()}>
        <Text class="text-xs text-warning" testID="run-status">{`measuring: ${runStatus()}`}</Text>
      </If>
      <Text class="text-xs text-muted-foreground" testID="last-go">{`go: ${lastGo() || "none"}`}</Text>
      <Text class="text-xs text-muted-foreground" testID="selected-id">{`id ${selectedId() ?? "none"}`}</Text>
      <Text class="text-xs text-muted-foreground tabular-nums" testID="status">
        {`${issues().length} issues, ${items().length} rows, selected ${selectedKey()}, row ${(indexById().get(selectedId() ?? "") ?? -1) + 1}`}
      </Text>
    </View>
  );
}

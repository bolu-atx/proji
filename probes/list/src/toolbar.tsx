// The probe's header: the layout, the tree component, the order, and what is selected. Each button
// calls the action that its key calls, and shows that key.

import { Text, View } from "nsh";

import { reorder, setTreeImpl, switchLayout, update100 } from "./actions";
import { rustSnapshot } from "./rust-list";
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
  const rust = () => treeImpl() === "rust-list" ? rustSnapshot() : null;
  const shownLayout = () => rust()?.layout ?? layout();
  return (
    <View class="h-11 flex-row items-center gap-2 border-b border-border px-4">
      <Button label="Tree" active={shownLayout() === "tree"} testID="layout-tree" onPress={() => shownLayout() !== "tree" && switchLayout()} />
      <Button label="Status" active={shownLayout() === "status"} testID="layout-status" onPress={() => shownLayout() !== "status" && switchLayout()} />
      <Text class="text-xs text-foreground" testID="hint-layout">{hint("layout.toggle")}</Text>
      <Button label="Tree component" active={treeImpl() === "nsh-tree"} testID="impl-tree" onPress={() => setTreeImpl("nsh-tree")} />
      <Button label="Flat list" active={treeImpl() === "flat-list"} testID="impl-list" onPress={() => setTreeImpl("flat-list")} />
      <Button label="Rust list" hint={hint("tree.impl")} active={treeImpl() === "rust-list"} testID="impl-rust" onPress={() => setTreeImpl("rust-list")} />
      <Button label="Update 100" testID="update-100" onPress={update100} />
      <Button label={`Order: ${rust()?.order ?? order()}`} hint={hint("order.cycle")} testID="reorder" onPress={reorder} />
      <View class="flex-1" />
      <If when={runStatus()}>
        <Text class="text-xs text-warning" testID="run-status">{`measuring: ${runStatus()}`}</Text>
      </If>
      <Text class="text-xs text-muted-foreground" testID="last-go">{`go: ${lastGo() || "none"}`}</Text>
      <Text class="text-xs text-muted-foreground" testID="selected-id">{`id ${(treeImpl() === "rust-list" ? rust()?.selectedId : selectedId()) ?? "none"}`}</Text>

    </View>
  );
}

/** Kept in the bottom bar so the version controls fit the supported window widths. */
export function SelectionStatus() {
  const rust = () => treeImpl() === "rust-list" ? rustSnapshot() : null;
  const selectedKey = () => rust()?.selectedKey ?? tree().byId.get(selectedId() ?? "")?.issue.key ?? selectedId() ?? "none";
  return (<Text class="text-xs text-muted-foreground tabular-nums" testID="status">
        {`${rust()?.issueCount ?? issues().length} issues, ${rust()?.rowCount ?? items().length} rows, selected ${selectedKey()}, row ${rust()?.rowNumber ?? (indexById().get(selectedId() ?? "") ?? -1) + 1}`}
      </Text>);
}

// The tree layout with NSH's `Tree`. It gets the nested items once per order, the open IDs and the
// selected ID from `state.ts`, and draws each row with the same `RowContent` as the lists. Its own
// keys (arrows, typeahead) must not run, because `keybindings.ts` has the keys: see
// `swallowTypeahead` there.

import { cleanup, computed, effect } from "nsh";
import { Tree, type TreeItem, type TreeRef } from "nsh/base";

import { select } from "../actions";
import { swallowTypeahead } from "../keybindings";
import { setScroller } from "../reveal";
import { RowContent } from "../rows";
import { expanded, selectedId, tree } from "../state";
import type { Node } from "../model";

function toItems(nodes: readonly Node[]): TreeItem[] {
  return nodes.map((node) => ({
    id: node.id,
    label: `${node.issue.key} ${node.issue.title}`,
    children: node.children.length > 0 ? toItems(node.children) : undefined,
  }));
}

export function TreeView() {
  let ref: TreeRef | undefined;
  const nested = computed(() => toItems(tree().roots));
  const openIds = computed(() => [...expanded()]);
  // `revealItem` returns nothing and the Tree gives no event when its scroll is done, so this promise
  // settles at once: it says only that the request was made.
  cleanup(
    setScroller((id) => {
      ref?.revealItem(id);
      return Promise.resolve();
    }),
  );
  cleanup(swallowTypeahead());
  // The tree has the keyboard focus whenever it shows, which is the hard case for the keys: its own
  // arrows and typeahead are live. A press on a row gives the focus back to it.
  effect(() => ref?.focus());
  return (
    <Tree
      ref={ref}
      testID="tree"
      accessibilityLabel="Issues"
      class="flex-1"
      items={nested()}
      expanded={openIds()}
      selected={selectedId()}
      onSelectedChange={({ selected }) => select(selected)}
      onExpandedChange={({ expanded: ids }) => expanded.set(new Set(ids))}
      renderItem={(entry) => (
        <RowContent item={() => tree().byId.get(entry.id) as Node} layout={() => "tree"} semantics={false} onPress={() => ref?.focus()} />
      )}
    />
  );
}

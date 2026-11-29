// What a person can do. The keys, the mouse and the scripted run all call these, so they cannot
// differ. A selection and an open row are kept by ID. Nothing here moves a row's state to a
// signal inside a row.

import { updateBackground100 } from "./background";

import { batch } from "nsh";
import { rustCommand } from "./rust-list";

import { headerId, isUnder, type Item } from "./model";
import { reveal } from "./reveal";
import { closedGroups, expanded, indexById, issues, items, layout, order, selectedId, tree, treeImpl, updateIssues, load, type TreeImpl } from "./state";

const NEXT_ORDER = { key: "reverse", reverse: "shuffle", shuffle: "key" } as const;

function itemById(id: string): Item | undefined {
  return items()[indexById().get(id) ?? -1];
}

/** Whether row `id` can open and close: a group header, or an issue with children in the tree layout. */
export function isParent(id: string): boolean {
  if (id.startsWith("status:")) return true;
  return layout() === "tree" && (tree().byId.get(id)?.children.length ?? 0) > 0;
}

/** Whether a parent or group is open. A row with no children is not open. */
export function isOpen(id: string): boolean {
  if (id.startsWith("status:")) return !closedGroups().has(id.slice("status:".length));
  return expanded().has(id);
}

/** Selects row `id` and brings it into view. */
export function select(id: string | null) {
  if (treeImpl() === "rust-list") { rustCommand("select", id ?? ""); return; }
  if (id === null || id === selectedId()) return;
  selectedId.set(id);
  reveal(id);
}

/** Moves the selection by `delta` rows. It stops at the first and last row: there is no wrap. With
 * no selection, it selects the first row. */
export function move(delta: number) {
  if (treeImpl() === "rust-list") { rustCommand("move", String(delta)); return; }
  const list = items();
  if (list.length === 0) return;
  const at = indexById().get(selectedId() ?? "");
  const next = at === undefined ? 0 : Math.min(list.length - 1, Math.max(0, at + delta));
  select(list[next].id);
}

/** Opens a parent or group. The selection stays where it is. */
export function open(id: string) {
  if (treeImpl() === "rust-list") { rustCommand("open", id); return; }
  if (id.startsWith("status:")) {
    const status = id.slice("status:".length);
    if (closedGroups().has(status)) closedGroups.set(without(closedGroups(), status));
  } else if (!expanded().has(id) && isParent(id)) {
    expanded.set(new Set(expanded()).add(id));
  }
  reveal(selectedId());
}

/** Closes a parent or group. If the selected row was inside it, the selection goes to it. */
export function close(id: string) {
  if (treeImpl() === "rust-list") { rustCommand("close", id); return; }
  batch(() => {
    if (id.startsWith("status:")) {
      const status = id.slice("status:".length);
      if (!closedGroups().has(status)) {
        closedGroups.set(new Set(closedGroups()).add(status));
        const selected = selectedId();
        if (selected !== null && tree().byId.get(selected)?.issue.status === status) selectedId.set(id);
      }
    } else if (expanded().has(id)) {
      expanded.set(without(expanded(), id));
      const selected = selectedId();
      if (selected !== null && selected !== id && isUnder(tree(), selected, id)) selectedId.set(id);
    }
  });
  reveal(selectedId());
}

/** Opens a closed parent, or closes an open one. */
export function toggle(id: string) {
  if (treeImpl() === "rust-list") { rustCommand("toggle", id); return; }
  if (!isParent(id)) return;
  if (isOpen(id)) close(id);
  else open(id);
}

/** `→`: opens the row, or goes to its first child. */
export function right() {
  if (treeImpl() === "rust-list") { rustCommand("right", ""); return; }
  const id = selectedId();
  if (id === null || !isParent(id)) return;
  if (!isOpen(id)) {
    open(id);
    return;
  }
  const next = items()[(indexById().get(id) ?? -1) + 1];
  if (next && (id.startsWith("status:") || next.kind === "issue")) select(next.id);
}

/** `←`: closes the row, or goes to its parent (or, in the status layout, to its group header). */
export function left() {
  if (treeImpl() === "rust-list") { rustCommand("left", ""); return; }
  const id = selectedId();
  if (id === null) return;
  if (isParent(id) && isOpen(id)) {
    close(id);
    return;
  }
  const item = itemById(id);
  if (!item || item.kind !== "issue") return;
  select(layout() === "tree" ? (item.parent?.id ?? null) : headerId(item.issue.status));
}

/** `Space`: opens or closes the selected row. */
export function toggleSelected() {
  if (treeImpl() === "rust-list") { rustCommand("toggle", ""); return; }
  const id = selectedId();
  if (id !== null) toggle(id);
}

/** `t`: switches between the layouts. The selected issue stays selected, and the rows around it
 * open if they must, so that it shows. */
export function switchLayout() {
  if (treeImpl() === "rust-list") { rustCommand("layout", ""); return; }
  const selected = selectedId();
  batch(() => {
    const next = layout() === "tree" ? "status" : "tree";
    // From a header there is no row to keep in the tree: take the group's first issue.
    let keep = selected;
    if (next === "tree" && keep?.startsWith("status:")) {
      const status = keep.slice("status:".length);
      keep = issues().find((issue) => issue.status === status)?.id ?? null;
    }
    layout.set(next);
    const node = keep === null ? undefined : tree().byId.get(keep);
    if (node && next === "tree") {
      const more = new Set(expanded());
      for (let p = node.parent; p !== null; p = p.parent) more.add(p.id);
      if (more.size !== expanded().size) expanded.set(more);
    } else if (node && closedGroups().has(node.issue.status)) {
      closedGroups.set(without(closedGroups(), node.issue.status));
    }
    selectedId.set(keep);
  });
  reveal(selectedId());
}

/** Orders the siblings in the next way: key, reverse, shuffle. The selection stays on the same
 * issue, and the issue stays in view. */
export function reorder() {
  if (treeImpl() === "rust-list") { rustCommand("reorder", ""); return; }
  order.set(NEXT_ORDER[order()]);
  reveal(selectedId());
}

/** Draws the tree layout with the other component. */
export function setTreeImpl(next: TreeImpl) {
  if (treeImpl() === next) return;
  const reset = next === "rust-list" || treeImpl() === "rust-list";
  treeImpl.set(next);
  if (next === "rust-list") issues.set([]);
  else if (reset) load();
  reveal(selectedId());
}

function without(set: ReadonlySet<string>, id: string): Set<string> {
  const copy = new Set(set);
  copy.delete(id);
  return copy;
}

/** Changes the next repeatable 100 issues in the active version. */
export function update100() {
  if (updateBackground100(() => { void reveal(selectedId()); })) return;
  if (treeImpl() === "rust-list") rustCommand("update");
  else { updateIssues(); reveal(selectedId()); }
}

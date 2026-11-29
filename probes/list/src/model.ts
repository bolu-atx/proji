// The issues as a tree, and the flat rows of both layouts. Plain functions on plain data: no
// signals here, so every rule can be tested alone and the state files stay small.
//
// Rows are `Node`s (an issue in the tree) and `Header`s (a status group). They keep no view state.
// Which rows are open, and which row is selected, is kept by issue ID in `state.ts`.

import type { IssueRow } from "list-native";

/** How the siblings are ordered. `key` is the order the issues came in. */
export type OrderMode = "key" | "reverse" | "shuffle";

/** An issue in the tree. Built again when the order changes, never when a row opens or closes. */
export interface Node {
  readonly kind: "issue";
  /** The issue's ID: the row's identity. */
  readonly id: string;
  readonly issue: IssueRow;
  /** How many parents are above it. */
  readonly depth: number;
  readonly parent: Node | null;
  readonly children: Node[];
  /** How many direct children are done. */
  readonly doneChildren: number;
}

/** A status group's header row, in the status layout. */
export interface Header {
  readonly kind: "header";
  /** `status:` and the status's name. It cannot be an issue ID, which is a number. */
  readonly id: string;
  readonly status: string;
  /** How many issues have this status, also while the group is closed. */
  readonly count: number;
}

/** A row of either layout. */
export type Item = Node | Header;

/** The issues as a tree. */
export interface Tree {
  readonly roots: Node[];
  readonly byId: Map<string, Node>;
}

/** The statuses, in the order of the groups. */
export const STATUS_ORDER = ["To Do", "In Progress", "In Review", "Blocked", "Done"];

/** The ID of a status group's header. */
export function headerId(status: string): string {
  return `status:${status}`;
}

/** A fixed, scrambled number for an ID: the same ID always gives the same number. */
function scramble(id: string): number {
  let h = 2166136261;
  for (let i = 0; i < id.length; i++) {
    h = Math.imul(h ^ id.charCodeAt(i), 16777619);
  }
  return h >>> 0;
}

/** `issues` in `order`. `key` is the input order. */
export function ordered<T extends { id: string }>(items: readonly T[], order: OrderMode): T[] {
  if (order === "reverse") return items.slice().reverse();
  if (order === "shuffle") return items.slice().sort((a, b) => scramble(a.id) - scramble(b.id));
  return items.slice();
}

/** Builds the tree. Children stay under their parent, and only siblings are ordered. An issue
 * whose parent is missing becomes a top issue. A parent always comes before its children in
 * `issues`. */
export function buildTree(issues: readonly IssueRow[], order: OrderMode): Tree {
  const kids = new Map<string, IssueRow[]>();
  const tops: IssueRow[] = [];
  const known = new Set(issues.map((i) => i.id));
  for (const issue of issues) {
    const parent = issue.parentId;
    if (parent == null || !known.has(parent)) {
      tops.push(issue);
    } else {
      const list = kids.get(parent);
      if (list) list.push(issue);
      else kids.set(parent, [issue]);
    }
  }
  const byId = new Map<string, Node>();
  const make = (issue: IssueRow, depth: number, parent: Node | null): Node => {
    const children: Node[] = [];
    const rows = ordered(kids.get(issue.id) ?? [], order);
    const node: Node = {
      kind: "issue",
      id: issue.id,
      issue,
      depth,
      parent,
      children,
      doneChildren: rows.filter((r) => r.statusCategory === "done").length,
    };
    byId.set(issue.id, node);
    for (const row of rows) children.push(make(row, depth + 1, node));
    return node;
  };
  return { roots: ordered(tops, order).map((issue) => make(issue, 0, null)), byId };
}

/** The rows of the tree layout: every node whose parents are all open, in tree order. */
export function flatten(roots: readonly Node[], open: ReadonlySet<string>): Node[] {
  const rows: Node[] = [];
  const walk = (nodes: readonly Node[]) => {
    for (const node of nodes) {
      rows.push(node);
      if (node.children.length > 0 && open.has(node.id)) walk(node.children);
    }
  };
  walk(roots);
  return rows;
}

/** The rows of the status layout: a header for each status that has issues, then its issues
 * unless the group is closed. All issues of a group are ordered together. */
export function groupByStatus(issues: readonly IssueRow[], tree: Tree, order: OrderMode, closed: ReadonlySet<string>): Item[] {
  const groups = new Map<string, Node[]>();
  for (const issue of issues) {
    const node = tree.byId.get(issue.id);
    if (!node) continue;
    const list = groups.get(issue.status);
    if (list) list.push(node);
    else groups.set(node.issue.status, [node]);
  }
  const names = [...STATUS_ORDER.filter((s) => groups.has(s)), ...[...groups.keys()].filter((s) => !STATUS_ORDER.includes(s))];
  const rows: Item[] = [];
  for (const status of names) {
    const nodes = groups.get(status) ?? [];
    rows.push({ kind: "header", id: headerId(status), status, count: nodes.length });
    if (!closed.has(status)) rows.push(...ordered(nodes, order));
  }
  return rows;
}

/** The IDs of the nodes that have children: the parents that start open. */
export function parentIds(tree: Tree): string[] {
  const ids: string[] = [];
  for (const node of tree.byId.values()) {
    if (node.children.length > 0) ids.push(node.id);
  }
  return ids;
}

/** The node with the most children, and its ID: the one the speed targets open and close. */
export function largestParent(tree: Tree): Node | null {
  let best: Node | null = null;
  for (const node of tree.byId.values()) {
    if (best === null || node.children.length > best.children.length) best = node;
  }
  return best && best.children.length > 0 ? best : null;
}

/** Whether `id` is `ancestor` or lies below it. */
export function isUnder(tree: Tree, id: string, ancestor: string): boolean {
  for (let node = tree.byId.get(id) ?? null; node !== null; node = node.parent) {
    if (node.id === ancestor) return true;
  }
  return false;
}

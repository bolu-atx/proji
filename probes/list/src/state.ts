// The two TSX variants' view state. The Rust list owns its separate data and view state. Everything is kept by issue ID,
// never in a row, because a `List` reuses its rows for other issues.

import { batch, computed, signal, untracked } from "nsh";
import { Fixture, type IssueRow } from "list-native";

import { buildTree, flatten, groupByStatus, parentIds, type Item, type OrderMode } from "./model";

/** The seed of the fake issues. `proji-fixture`'s tests pin the data for seed 1. */
export const SEED = 1;

/** The two layouts. `t` switches between them. */
export type Layout = "tree" | "status";

/** The two TSX renderers and the independent Rust-owned comparison. */
export type TreeImpl = "nsh-tree" | "flat-list" | "rust-list";

/** The issues from Rust. Empty until `load` runs, and also when loading failed. */
export const issues = signal<readonly IssueRow[]>([]);
/** The message of a failed load, or nothing. */
export const loadError = signal<string | null>(null);

export const order = signal<OrderMode>("key");
export const layout = signal<Layout>("tree");
export const treeImpl = signal<TreeImpl>("flat-list");

/** The ID of the selected row: an issue's ID, or a header's (`status:To Do`). */
export const selectedId = signal<string | null>(null);
/** The IDs of the open parents, in the tree layout. */
export const expanded = signal<ReadonlySet<string>>(new Set());
/** The names of the closed status groups, in the status layout. */
export const closedGroups = signal<ReadonlySet<string>>(new Set());

/** What a scripted measurement run is doing, or empty. */
export const runStatus = signal("");

/** What the last `g` sequence did. Only the probe shows it, to prove that `g i` is ours. */
export const lastGo = signal("");

export const tree = computed(() => buildTree(issues(), order()));

/** The rows of the layout that shows. */
export const items = computed<readonly Item[]>(() =>
  layout() === "tree" ? flatten(tree().roots, expanded()) : groupByStatus(issues(), tree(), order(), closedGroups()),
);

/** Where each row is, by ID. */
export const indexById = computed(() => {
  const map = new Map<string, number>();
  items().forEach((item, index) => map.set(item.id, index));
  return map;
});

/** Loads the issues from Rust. Every parent starts open, and the first row is selected. A failure
 * leaves no issues and sets `loadError`. */
export function load() {
  // `App` runs inside its window's content binding, so a signal read in its body would make the
  // whole app build again at each change. Reading here must not subscribe.
  untracked(read);
}

function read() {
  updateRound = 0;
  try {
    const rows = Fixture.issues(SEED);
    batch(() => {
      loadError.set(null);
      issues.set(rows);
      expanded.set(new Set(parentIds(tree())));
      closedGroups.set(new Set());
      selectedId.set(items()[0]?.id ?? null);
    });
  } catch (error) {
    batch(() => {
      issues.set([]);
      loadError.set(error instanceof Error ? error.message : String(error));
      selectedId.set(null);
    });
  }
}

let updateRound = 0;
/** Applies 100 replacements once, preserving the objects of unchanged issues. */
export function updateIssues() {
  const changes = new Map(Fixture.updates(SEED, ++updateRound).map((row) => [row.id, row]));
  batch(() => {
    issues.set(issues().map((row) => changes.get(row.id) ?? row));
    const id = selectedId();
    const node = id === null ? undefined : tree().byId.get(id);
    if (layout() === "status" && node && closedGroups().has(node.issue.status)) {
      const next = new Set(closedGroups()); next.delete(node.issue.status); closedGroups.set(next);
    }
  });
}

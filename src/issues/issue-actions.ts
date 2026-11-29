// The actions of the issue list for the one action list. No NSH calls: the state gives the
// functions, so a test can check the list with stand-ins. See docs/shortcuts.md.

import type { SortKey } from "jira";

import type { Action } from "../shortcuts/action";

/** What the actions do. `issues-state.ts` makes the real ones. */
export interface IssueControls {
  move(step: 1 | -1): void;
  toggle(): void;
  right(): void;
  left(): void;
  openAll(): void;
  closeAll(): void;
  setLayout(layout: "tree" | "status"): void;
  toggleLayout(): void;
  goTo(view: string): void;
  /** Moves the keyboard focus to the list. */
  showList(): void;
  reload(): void;
  /** Sorts by a key. The direction stays. */
  sortBy(key: SortKey): void;
  /** Reverses the direction of the sort. */
  reverseSort(): void;
  /** Opens the filter menu. */
  openFilter(): void;
  /** Removes every filter of the view. */
  clearFilters(): void;
  /** Whether a filter is on. */
  hasFilters(): boolean;
  syncNow(): void;
  openInJira(): void;
  copyKey(): void;
  /** Whether a selected row is an issue. */
  hasIssue(): boolean;
  /** Whether the selected row can open or close. */
  canToggle(): boolean;
  /** Whether "Sync now" can run. */
  canSync(): boolean;
}

/** The actions. Movement repeats and beats a focused list. */
export function issueActions(issues: IssueControls): Action[] {
  const move = (id: string, label: string, keys: string[], step: 1 | -1): Action => ({
    id,
    label,
    group: "Issues",
    keys,
    contexts: ["list"],
    repeat: true,
    overFocused: true,
    run: () => issues.move(step),
  });
  return [
    { id: "view.issues", label: "Go to Issues", group: "View", keys: ["mod+1"], contexts: ["global"], run: () => issues.showList() },
    { id: "view.mine", label: "Go to My Issues", group: "View", keys: ["g i"], contexts: ["global"], run: () => issues.goTo("mine") },
    { id: "view.all", label: "Go to All Issues", group: "View", keys: ["g a"], contexts: ["global"], run: () => issues.goTo("all") },
    move("list.next", "Go to the next issue", ["j", "down"], 1),
    move("list.previous", "Go to the previous issue", ["k", "up"], -1),
    { id: "list.toggle", label: "Open or close the row", group: "Issues", keys: ["space"], contexts: ["list"], enabled: () => issues.canToggle(), run: () => issues.toggle() },
    { id: "list.right", label: "Open the row or go to its first child", group: "Issues", keys: ["right"], contexts: ["list"], overFocused: true, run: () => issues.right() },
    { id: "list.left", label: "Close the row or go to its parent", group: "Issues", keys: ["left"], contexts: ["list"], overFocused: true, run: () => issues.left() },
    { id: "list.layout", label: "Switch between tree and status layouts", group: "Issues", keys: ["t"], contexts: ["list"], run: () => issues.toggleLayout() },
    { id: "list.layout.tree", label: "Show the tree layout", group: "Issues", keys: [], contexts: ["list"], run: () => issues.setLayout("tree") },
    { id: "list.layout.status", label: "Show the status layout", group: "Issues", keys: [], contexts: ["list"], run: () => issues.setLayout("status") },
    { id: "list.openAll", label: "Open all rows", group: "Issues", keys: [], contexts: ["list"], run: () => issues.openAll() },
    { id: "list.closeAll", label: "Close all rows", group: "Issues", keys: [], contexts: ["list"], run: () => issues.closeAll() },
    // Sort and filter (story 4.3). `f` is free: `s`, `a` and `c` stay for the write features.
    { id: "list.filter", label: "Filter issues", group: "Issues", keys: ["f"], contexts: ["list"], run: () => issues.openFilter() },
    { id: "list.filter.clear", label: "Clear filters", group: "Issues", keys: [], contexts: ["list"], enabled: () => issues.hasFilters(), run: () => issues.clearFilters() },
    { id: "list.sort.updated", label: "Sort by updated", group: "Issues", keys: [], contexts: ["list"], run: () => issues.sortBy("updated") },
    { id: "list.sort.created", label: "Sort by created", group: "Issues", keys: [], contexts: ["list"], run: () => issues.sortBy("created") },
    { id: "list.sort.priority", label: "Sort by priority", group: "Issues", keys: [], contexts: ["list"], run: () => issues.sortBy("priority") },
    { id: "list.sort.key", label: "Sort by key", group: "Issues", keys: [], contexts: ["list"], run: () => issues.sortBy("key") },
    { id: "list.sort.reverse", label: "Reverse the sort order", group: "Issues", keys: [], contexts: ["list"], run: () => issues.reverseSort() },
    { id: "list.reload", label: "Read the saved issues again", group: "Issues", keys: [], contexts: ["global"], run: () => issues.reload() },
    { id: "issue.openInJira", label: "Open in Jira", group: "Issues", keys: ["o"], contexts: ["list", "details"], enabled: () => issues.hasIssue(), run: () => issues.openInJira() },
    { id: "issue.copyKey", label: "Copy issue key", group: "Issues", keys: ["mod+shift+c"], contexts: ["list", "details"], enabled: () => issues.hasIssue(), run: () => issues.copyKey() },
    // No `repeat`: holding Cmd+R does not start more syncs.
    { id: "sync.now", label: "Sync now", group: "Sync", keys: ["mod+r"], contexts: ["global"], enabled: () => issues.canSync(), run: () => issues.syncNow() },
  ];
}

// The actions of the relationships and of back and forward (story 4.2) for the one action list. No NSH
// calls: the state gives the functions. See docs/shortcuts.md.
//
// - The relationships have their own context, `relations` (the details pane while they have the focus), so
//   that j, k, the arrows and Enter take the pane's keys ONLY then. In the rest of the pane the arrow keys
//   still scroll it.
// - `Cmd+[` and `Cmd+]` (back and forward) are the keys of macOS's back and forward in other apps. The
//   list and the details use neither, and NSH accepts both.
// - "Open the parent", "Open the first child" and "Open the first open blocker" have no key. Each is
//   disabled when Rust's data has no such issue.

import type { Action } from "../shortcuts/action";

/** What the actions do. `relations-state.ts` makes the real ones. */
export interface RelationsControls {
  focusRelations(): void;
  canFocusRelations(): boolean;
  moveActive(step: 1 | -1): void;
  openActive(): void;
  canOpenActive(): boolean;
  /** Esc in the relationships: the focus stays in the pane, outside the relationships. */
  leave(): void;
  back(): void;
  forward(): void;
  canBack(): boolean;
  canForward(): boolean;
  openParent(): void;
  canOpenParent(): boolean;
  openFirstChild(): void;
  canOpenFirstChild(): boolean;
  openFirstBlocker(): void;
  canOpenFirstBlocker(): boolean;
}

/** The actions. Movement repeats and beats a focused pane. */
export function relationsActions(c: RelationsControls): Action[] {
  const move = (id: string, label: string, keys: string[], step: 1 | -1): Action => ({
    id,
    label,
    group: "Relationships",
    keys,
    contexts: ["relations"],
    repeat: true,
    overFocused: true,
    run: () => c.moveActive(step),
  });
  const here = ["list", "timeline", "planning", "sprint", "map", "details", "relations"] as const;
  return [
    { id: "relations.focus", label: "Go to relationships", group: "Relationships", keys: ["r"], contexts: [...here], enabled: () => c.canFocusRelations(), run: () => c.focusRelations() },
    move("relations.next", "Go to the next relationship", ["j", "down"], 1),
    move("relations.previous", "Go to the previous relationship", ["k", "up"], -1),
    // `forFocus`: a pressed entry may hold the keyboard focus, and Enter must open the one with the cursor.
    { id: "relations.open", label: "Open the relationship", group: "Relationships", keys: ["enter"], contexts: ["relations"], forFocus: true, enabled: () => c.canOpenActive(), run: () => c.openActive() },
    // Esc goes one step at a time: from the relationships to the rest of the pane (`details.back` then goes to the list).
    { id: "relations.leave", label: "Leave the relationships", group: "Relationships", keys: ["escape"], contexts: ["relations"], run: () => c.leave() },
    { id: "nav.back", label: "Go back", group: "Relationships", keys: ["mod+["], contexts: ["global"], enabled: () => c.canBack(), run: () => c.back() },
    { id: "nav.forward", label: "Go forward", group: "Relationships", keys: ["mod+]"], contexts: ["global"], enabled: () => c.canForward(), run: () => c.forward() },
    { id: "relations.openParent", label: "Open the parent", group: "Relationships", keys: [], contexts: [...here], enabled: () => c.canOpenParent(), run: () => c.openParent() },
    { id: "relations.openFirstChild", label: "Open the first child", group: "Relationships", keys: [], contexts: [...here], enabled: () => c.canOpenFirstChild(), run: () => c.openFirstChild() },
    { id: "relations.openFirstBlocker", label: "Open the first open blocker", group: "Relationships", keys: [], contexts: [...here], enabled: () => c.canOpenFirstBlocker(), run: () => c.openFirstBlocker() },
  ];
}

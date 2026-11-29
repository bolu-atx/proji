// Which pane has the focus, and where F6 goes. No NSH calls.

/** The panes that F6 moves between, in this order. Only the sidebar can hide. The rail and the
 * title bar are not panes: Tab reaches them. */
export type PaneId = "sidebar" | "main" | "details";

/** Where the focus is: a pane, or somewhere else (the rail, the title bar, the hint bar). */
export type FocusPlace = PaneId | "other";

/** The pane after `from` (step 1) or before it (step -1) among the panes that show, wrapping at the
 * ends. From "other", the next pane is the first and the previous is the last. */
export function cyclePane(visible: readonly PaneId[], from: FocusPlace, step: 1 | -1): PaneId {
  const at = visible.indexOf(from as PaneId);
  if (at < 0) return step === 1 ? visible[0]! : visible[visible.length - 1]!;
  return visible[(at + step + visible.length) % visible.length]!;
}

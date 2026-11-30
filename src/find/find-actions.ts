// The actions of the find window (stories 6.1 and 6.2) for the one action list. `find.open` is global: it
// opens the window from every view, and it is in the palette. The others are `dialog` actions: they work only
// while a layer is open, and each one is enabled only while the find window is. They all use a modifier, so
// typing letters in the search field never runs one; "Search Jira" (Cmd+Enter) and "Copy the key" (Shift+Cmd+C) run
// while the field has the focus (`when: "always"`): the field takes both keys itself otherwise. No NSH calls: the state gives the functions.

import type { Action } from "../shortcuts/action";

/** The action that opens the find window, and closes it when it is open. */
export const FIND_ACTION_ID = "find.open";

/** What the actions do. `find-state.ts` makes the real ones. */
export interface FindControls {
  /** Opens the window, or closes it when it is open. */
  toggle(): void;
  /** Whether the window is open. */
  isOpen(): boolean;
  /** Highlights the next (1) or previous (-1) result. */
  move(step: 1 | -1): void;
  /** Searches Jira for the text, because the person asked. */
  searchJira(): void;
  /** Whether there is text to search Jira for. */
  canSearchJira(): boolean;
  /** Opens the highlighted result in Jira. */
  openInJira(): void;
  /** Copies the key of the highlighted result. */
  copyKey(): void;
  /** Whether a result is highlighted. */
  hasResult(): boolean;
}

/** The find window's actions. */
export function findActions(find: FindControls): Action[] {
  const inWindow = (id: string, label: string, key: string, enabled: () => boolean, run: () => void, repeat = false, when?: "always"): Action => ({
    id,
    label,
    group: "Find",
    keys: [key],
    contexts: ["dialog"],
    enabled: () => find.isOpen() && enabled(),
    run,
    ...(repeat ? { repeat: true } : {}),
    ...(when !== undefined ? { when } : {}),
  });
  return [
    { id: FIND_ACTION_ID, label: "Find an issue", group: "Issues", keys: ["mod+f"], contexts: ["global"], run: () => find.toggle() },
    inWindow("find.next", "Go to the next result", "ctrl+n", () => true, () => find.move(1), true),
    inWindow("find.previous", "Go to the previous result", "ctrl+p", () => true, () => find.move(-1), true),
    // Cmd+Enter is pressed while the search field has the focus. The field uses it, so the
    // binding needs `when: "always"` to fire while typing (as the comment editor's Post does).
    inWindow("find.searchJira", "Search Jira for the text", "mod+enter", () => find.canSearchJira(), () => find.searchJira(), false, "always"),
    inWindow("find.openInJira", "Open the result in Jira", "mod+o", () => find.hasResult(), () => find.openInJira()),
    inWindow("find.copyKey", "Copy the key of the result", "mod+shift+c", () => find.hasResult(), () => find.copyKey(), false, "always"),
  ];
}
